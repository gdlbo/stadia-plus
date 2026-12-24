// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

package dev.slint.android

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.annotation.TargetApi
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.res.Configuration
import android.graphics.Insets
import android.graphics.PorterDuff
import android.graphics.Rect
import android.os.Build
import android.text.Editable
import android.text.Selection
import android.text.SpannableStringBuilder
import android.util.Log
import android.view.ActionMode
import android.view.Gravity
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.Window
import android.view.WindowInsets
import android.view.WindowInsetsAnimation
import android.view.WindowInsetsController
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.PopupWindow
import android.window.OnBackInvokedDispatcher
import java.util.concurrent.ExecutionException
import java.util.concurrent.FutureTask

@SuppressLint("ViewConstructor")
private class InputHandle(
    private val rootView: SlintInputView,
    private val id: Int,
) : ImageView(rootView.context) {
    private val popupWindow = PopupWindow(context, null, android.R.attr.textSelectHandleWindowStyle)
    private val offsetX: Int
    private var cursorX = 0
    private var cursorY = 0
    private var pressedX = 0f
    private var pressedY = 0f

    init {
        popupWindow.isSplitTouchEnabled = true
        popupWindow.isClippingEnabled = false
        val (attr, offsetQuarters) =
            when (id) {
                SELECTION_START -> android.R.attr.textSelectHandleLeft to 3
                SELECTION_END -> android.R.attr.textSelectHandleRight to 1
                else -> android.R.attr.textSelectHandle to 2
            }
        val attrs = context.theme.obtainStyledAttributes(intArrayOf(attr))
        val drawable = attrs.getDrawable(0)
        attrs.recycle()
        val width = drawable?.intrinsicWidth ?: 0
        offsetX = offsetQuarters * width / 4
        popupWindow.width = width
        popupWindow.height = drawable?.intrinsicHeight ?: 0
        setImageDrawable(drawable)
        popupWindow.contentView = this
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(ev: MotionEvent): Boolean {
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                pressedX = ev.rawX - cursorX
                pressedY = ev.rawY - cursorY
            }
            MotionEvent.ACTION_MOVE -> {
                rootView.finishActionMenu()
                SlintAndroidJavaHelper.moveCursorHandle(
                    id,
                    Math.round(ev.rawX - pressedX),
                    Math.round(ev.rawY - pressedY),
                )
            }
        }
        return true
    }

    fun setPosition(
        x: Int,
        y: Int,
    ) {
        cursorX = x
        cursorY = y
        val popupX = x - offsetX
        if (popupWindow.isShowing) {
            popupWindow.update(popupX, y, -1, -1)
        } else {
            popupWindow.showAtLocation(rootView, Gravity.NO_GRAVITY, popupX, y)
        }
    }

    fun hide() {
        popupWindow.dismiss()
    }

    fun setHandleColor(color: Int) {
        setColorFilter(color, PorterDuff.Mode.SRC_IN)
    }

    companion object {
        // IDs expected by callback_move_cursor_handle in javahelper.rs.
        const val CURSOR = 0
        const val SELECTION_START = 1
        const val SELECTION_END = 2
    }
}

private class SlintInputView(
    context: Context,
) : View(context) {
    private var text = ""
    private var cursorPosition = 0
    private var anchorPosition = 0
    private var inputType = EditorInfo.TYPE_CLASS_TEXT
    private var inBatch = 0
    private var pending = false
    private var hasPreedit = false
    private var editable = SlintEditable()

    private var cursorHandle: InputHandle? = null
    private var leftHandle: InputHandle? = null
    private var rightHandle: InputHandle? = null
    private var handleColor: Int? = null
    private val selectionRect = Rect()
    private var currentActionMode: ActionMode? = null
    private var actionMenuDeferred = false

    private inner class SlintEditable : SpannableStringBuilder(text) {
        override fun replace(
            start: Int,
            end: Int,
            tb: CharSequence,
            tbstart: Int,
            tbend: Int,
        ): SpannableStringBuilder {
            super.replace(start, end, tb, tbstart, tbend)
            hideCursor()
            if (inBatch == 0) {
                update()
            } else {
                pending = true
            }
            return this
        }

        fun update() {
            pending = false
            text = toString()
            cursorPosition = Selection.getSelectionStart(this)
            anchorPosition = Selection.getSelectionEnd(this)
            val composingStart = BaseInputConnection.getComposingSpanStart(this)
            val composingEnd = BaseInputConnection.getComposingSpanEnd(this)
            hasPreedit = composingStart != composingEnd
            SlintAndroidJavaHelper.updateText(
                text,
                cursorPosition,
                anchorPosition,
                composingStart,
                composingEnd,
            )
        }

        fun updateSelection() {
            val newCursor = Selection.getSelectionStart(this)
            val newAnchor = Selection.getSelectionEnd(this)
            val composingStart = BaseInputConnection.getComposingSpanStart(this)
            val composingEnd = BaseInputConnection.getComposingSpanEnd(this)
            val newHasPreedit = composingStart != composingEnd
            if (newCursor == cursorPosition && newAnchor == anchorPosition && newHasPreedit == hasPreedit) {
                return
            }
            if (hasPreedit || newHasPreedit) {
                update()
            } else {
                cursorPosition = newCursor
                anchorPosition = newAnchor
                SlintAndroidJavaHelper.updateSelection(newCursor, newAnchor)
            }
            context.getSystemService(InputMethodManager::class.java)?.updateSelection(
                this@SlintInputView,
                newCursor,
                newAnchor,
                composingStart,
                composingEnd,
            )
        }
    }

    init {
        isFocusable = true
        isFocusableInTouchMode = true
    }

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = inputType
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
        outAttrs.initialSelStart = cursorPosition
        outAttrs.initialSelEnd = anchorPosition
        return object : BaseInputConnection(this, true) {
            override fun getEditable(): Editable = this@SlintInputView.editable

            override fun beginBatchEdit(): Boolean {
                inBatch += 1
                return super.beginBatchEdit()
            }

            override fun endBatchEdit(): Boolean {
                inBatch -= 1
                if (inBatch == 0) {
                    if (pending) {
                        this@SlintInputView.editable.update()
                    } else {
                        this@SlintInputView.editable.updateSelection()
                    }
                }
                return super.endBatchEdit()
            }

            override fun setSelection(
                start: Int,
                end: Int,
            ): Boolean {
                val result = super.setSelection(start, end)
                if (inBatch == 0) {
                    this@SlintInputView.editable.updateSelection()
                }
                return result
            }
        }
    }

    fun setText(
        newText: String,
        newCursor: Int,
        newAnchor: Int,
        preeditStart: Int,
        preeditEnd: Int,
        newInputType: Int,
    ) {
        val typeChanged = inputType != newInputType
        val textChanged = text != newText
        val selectionChanged = cursorPosition != newCursor || anchorPosition != newAnchor

        text = newText
        cursorPosition = newCursor
        anchorPosition = newAnchor
        hasPreedit = preeditStart != preeditEnd
        inputType = newInputType

        val imm = context.getSystemService(InputMethodManager::class.java)
        if (typeChanged) {
            editable = SlintEditable()
            Selection.setSelection(editable, newCursor, newAnchor)
            imm?.restartInput(this)
        } else if (textChanged || selectionChanged) {
            inBatch += 1
            try {
                if (textChanged) {
                    editable.replace(0, editable.length, newText)
                }
                if (Selection.getSelectionStart(editable) != newCursor ||
                    Selection.getSelectionEnd(editable) != newAnchor
                ) {
                    Selection.setSelection(editable, newCursor, newAnchor)
                }
            } finally {
                inBatch -= 1
                pending = false
            }
            imm?.updateSelection(this, newCursor, newAnchor, preeditStart, preeditEnd)
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        SlintAndroidJavaHelper.setNightMode(newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK)
        SlintAndroidJavaHelper.setFontScale(newConfig.fontScale)
    }

    private fun updateHandle(
        current: InputHandle?,
        id: Int,
        x: Int,
        y: Int,
    ): InputHandle? {
        if (x == -1) {
            current?.hide()
            return current
        }
        val handle =
            current ?: InputHandle(this, id).also { created ->
                handleColor?.let(created::setHandleColor)
            }
        handle.setPosition(x, y)
        return handle
    }

    fun hideCursor() {
        setCursorPos(0, 0, 0, 0, 0, 0)
    }

    // numHandles: 0 = hidden, 1 = cursor handle, 2 = selection handles
    fun setCursorPos(
        leftX: Int,
        leftY: Int,
        rightX: Int,
        rightY: Int,
        cursorHeight: Int,
        numHandles: Int,
    ) {
        var handleHeight = 0
        when (numHandles) {
            1 -> {
                leftHandle?.hide()
                rightHandle?.hide()
                cursorHandle = updateHandle(cursorHandle, InputHandle.CURSOR, leftX, leftY)
                if (leftX != -1) {
                    handleHeight = cursorHandle?.height ?: 0
                }
            }
            2 -> {
                cursorHandle?.hide()
                leftHandle = updateHandle(leftHandle, InputHandle.SELECTION_START, leftX, leftY)
                if (leftX != -1) {
                    handleHeight = leftHandle?.height ?: 0
                }
                rightHandle = updateHandle(rightHandle, InputHandle.SELECTION_END, rightX, rightY)
                if (rightX != -1) {
                    handleHeight = rightHandle?.height ?: 0
                }
                if (!actionMenuDeferred) {
                    showActionMenu()
                }
            }
            else -> {
                handleHeight = cursorHandle?.height ?: 0
                cursorHandle?.hide()
                leftHandle?.hide()
                rightHandle?.hide()
                finishActionMenu()
            }
        }

        selectionRect.set(
            minOf(leftX, rightX),
            minOf(leftY, rightY) - cursorHeight,
            maxOf(leftX, rightX),
            maxOf(leftY, rightY) + handleHeight,
        )
        currentActionMode?.invalidateContentRect()
    }

    fun setHandleColor(color: Int) {
        handleColor = color
        listOf(cursorHandle, leftHandle, rightHandle).forEach { it?.setHandleColor(color) }
    }

    fun showActionMenu() {
        currentActionMode?.let { mode ->
            mode.invalidate()
            mode.hide(0)
            return
        }
        val action =
            object : ActionMode.Callback2() {
                @SuppressLint("ResourceType")
                override fun onCreateActionMode(
                    mode: ActionMode,
                    menu: Menu,
                ): Boolean {
                    mode.title = null
                    mode.subtitle = null
                    mode.titleOptionalHint = true
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                        menu.setGroupDividerEnabled(true)
                    }

                    val attrs =
                        context.obtainStyledAttributes(
                            intArrayOf(
                                android.R.attr.actionModeCutDrawable,
                                android.R.attr.actionModeCopyDrawable,
                                android.R.attr.actionModePasteDrawable,
                                android.R.attr.actionModeSelectAllDrawable,
                            ),
                        )
                    try {
                        menu.add(Menu.FIRST, MENU_CUT, 0, android.R.string.cut)
                            .setAlphabeticShortcut('x')
                            .setIcon(attrs.getDrawable(0))
                        menu.add(Menu.FIRST, MENU_COPY, 1, android.R.string.copy)
                            .setAlphabeticShortcut('c')
                            .setIcon(attrs.getDrawable(1))
                        menu.add(Menu.FIRST, MENU_PASTE, 2, android.R.string.paste)
                            .setAlphabeticShortcut('v')
                            .setIcon(attrs.getDrawable(2))
                        menu.add(Menu.FIRST, MENU_SELECT_ALL, 3, android.R.string.selectAll)
                            .setAlphabeticShortcut('a')
                            .setIcon(attrs.getDrawable(3))
                    } finally {
                        attrs.recycle()
                    }
                    return true
                }

                override fun onPrepareActionMode(
                    mode: ActionMode,
                    menu: Menu,
                ): Boolean {
                    val selStart = Selection.getSelectionStart(editable)
                    val selEnd = Selection.getSelectionEnd(editable)
                    val start = minOf(selStart, selEnd)
                    val end = maxOf(selStart, selEnd)
                    val hasSelection = start >= 0 && start != end
                    val isEditable = (inputType and EditorInfo.TYPE_MASK_CLASS) != EditorInfo.TYPE_NULL
                    val isPassword =
                        (inputType and EditorInfo.TYPE_MASK_VARIATION) == EditorInfo.TYPE_TEXT_VARIATION_PASSWORD
                    val clipboard = context.getSystemService(ClipboardManager::class.java)
                    menu.findItem(MENU_CUT)?.isVisible = hasSelection && isEditable && !isPassword
                    menu.findItem(MENU_COPY)?.isVisible = hasSelection && !isPassword
                    menu.findItem(MENU_PASTE)?.isVisible = isEditable && clipboard?.hasPrimaryClip() == true
                    menu.findItem(MENU_SELECT_ALL)?.isVisible = start > 0 || end < editable.length
                    return true
                }

                override fun onActionItemClicked(
                    mode: ActionMode,
                    item: MenuItem,
                ): Boolean {
                    SlintAndroidJavaHelper.popupMenuAction(item.itemId)
                    mode.finish()
                    return true
                }

                override fun onDestroyActionMode(action: ActionMode) {
                    currentActionMode = null
                }

                override fun onGetContentRect(
                    mode: ActionMode,
                    view: View,
                    outRect: Rect,
                ) {
                    val location = IntArray(2)
                    view.getLocationInWindow(location)
                    outRect.set(selectionRect)
                    outRect.offset(-location[0], -location[1])
                }
            }
        currentActionMode = startActionMode(action, ActionMode.TYPE_FLOATING)
    }

    fun deferActionMenu(deferred: Boolean) {
        actionMenuDeferred = deferred
        if (deferred) {
            finishActionMenu()
        }
    }

    fun finishActionMenu() {
        currentActionMode?.finish()
        currentActionMode = null
    }

    companion object {
        // IDs expected by callback_popup_menu_action in javahelper.rs.
        private const val MENU_CUT = 0
        private const val MENU_COPY = 1
        private const val MENU_PASTE = 2
        private const val MENU_SELECT_ALL = 3
    }
}

class SlintAndroidJavaHelper(
    private val activity: Activity,
) {
    private val inputView = SlintInputView(activity)

    init {
        activity.runOnUiThread(::attachInputView)
    }

    private fun attachInputView() {
        val params =
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
        activity.addContentView(inputView, params)
        val root = rootView()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            root.setOnApplyWindowInsetsListener { _, insets -> dispatchInsets(insets) }
            root.requestApplyInsets()
            // Attach to inputView rather than decor root to avoid IME surface glitches on some ROMs.
            inputView.setWindowInsetsAnimationCallback(
                object : WindowInsetsAnimation.Callback(DISPATCH_MODE_CONTINUE_ON_SUBTREE) {
                    override fun onProgress(
                        insets: WindowInsets,
                        runningAnimations: List<WindowInsetsAnimation>,
                    ): WindowInsets = dispatchInsets(insets)
                },
            )
        } else {
            root.viewTreeObserver.addOnGlobalLayoutListener(::dispatchLayoutInsets)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            activity.onBackInvokedDispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                ::onBackInvoked,
            )
        }
    }

    private fun rootView(): View = activity.window.decorView.rootView

    @TargetApi(Build.VERSION_CODES.R)
    private fun dispatchInsets(insets: WindowInsets): WindowInsets {
        val metrics = activity.windowManager.currentWindowMetrics
        val keyboard = insets.getInsets(WindowInsets.Type.ime())
        sendInsets(
            metrics.bounds,
            safeAreaPx(activity, metrics.windowInsets),
            Rect(keyboard.left, keyboard.top, keyboard.right, keyboard.bottom),
        )
        return insets
    }

    private fun dispatchLayoutInsets() {
        val windowRect = get_view_rect()
        val safeArea = get_safe_area()
        val visibleRect = Rect()
        rootView().getWindowVisibleDisplayFrame(visibleRect)
        val top = windowRect.top - visibleRect.top
        val left = windowRect.left - visibleRect.left
        val bottom = windowRect.bottom - visibleRect.bottom
        val right = windowRect.right - visibleRect.right
        val keyboard = Rect()
        when {
            bottom >= maxOf(left, maxOf(top, right)) -> keyboard.bottom = bottom
            left >= maxOf(top, right) -> keyboard.left = left
            top >= right -> keyboard.top = top
            else -> keyboard.right = right
        }
        sendInsets(windowRect, safeArea, keyboard)
    }

    fun show_keyboard() {
        activity.runOnUiThread {
            inputView.requestFocus()
            activity.getSystemService(InputMethodManager::class.java)?.showSoftInput(inputView, 0)
        }
    }

    fun hide_keyboard() {
        activity.runOnUiThread {
            activity.getSystemService(InputMethodManager::class.java)
                ?.hideSoftInputFromWindow(inputView.windowToken, 0)
            inputView.clearFocus()
            inputView.hideCursor()
        }
    }

    fun finish_activity() {
        activity.runOnUiThread(activity::finish)
    }

    fun set_imm_data(
        text: String,
        cursorPosition: Int,
        anchorPosition: Int,
        preeditStart: Int,
        preeditEnd: Int,
        curX: Int,
        curY: Int,
        anchorX: Int,
        anchorY: Int,
        cursorHeight: Int,
        inputType: Int,
        showCursorHandles: Boolean,
    ) {
        activity.runOnUiThread {
            val selStart = minOf(cursorPosition, anchorPosition)
            val selEnd = maxOf(cursorPosition, anchorPosition)
            inputView.setText(text, selStart, selEnd, preeditStart, preeditEnd, inputType)
            val numHandles =
                if (!showCursorHandles) {
                    0
                } else if (cursorPosition == anchorPosition) {
                    1
                } else {
                    2
                }
            if (cursorPosition < anchorPosition) {
                inputView.setCursorPos(curX, curY, anchorX, anchorY, cursorHeight, numHandles)
            } else {
                inputView.setCursorPos(anchorX, anchorY, curX, curY, cursorHeight, numHandles)
            }
        }
    }

    fun set_handle_color(color: Int) {
        activity.runOnUiThread { inputView.setHandleColor(color) }
    }

    fun set_light_system_bars(light: Boolean) {
        activity.runOnUiThread { applyLightSystemBars(activity.window, light) }
    }

    fun color_scheme(): Int = activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK

    fun font_scale(): Float = activity.resources.configuration.fontScale

    fun horizontal_scroll_factor(): Float = ViewConfiguration.get(activity).scaledHorizontalScrollFactor

    fun vertical_scroll_factor(): Float = ViewConfiguration.get(activity).scaledVerticalScrollFactor

    fun animators_enabled(): Boolean = ValueAnimator.areAnimatorsEnabled()

    fun accent_color(): Int {
        val attrs = activity.theme.obtainStyledAttributes(intArrayOf(android.R.attr.colorAccent))
        return try {
            attrs.getColor(0, 0)
        } finally {
            attrs.recycle()
        }
    }

    fun get_view_rect(): Rect =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            activity.windowManager.currentWindowMetrics.bounds
        } else {
            val root = rootView()
            Rect(root.left, root.top, root.right, root.bottom)
        }

    fun get_safe_area(): Rect = safeAreaPx(activity)

    fun show_action_menu() {
        activity.runOnUiThread(inputView::showActionMenu)
    }

    fun defer_action_menu(deferred: Boolean) {
        activity.runOnUiThread { inputView.deferActionMenu(deferred) }
    }

    fun hide_action_menu() {
        activity.runOnUiThread(inputView::finishActionMenu)
    }

    fun get_clipboard(): String? {
        val future =
            FutureTask {
                val clip = activity.getSystemService(ClipboardManager::class.java)?.primaryClip
                if (clip == null || clip.itemCount == 0) {
                    null
                } else {
                    clip.getItemAt(0).coerceToText(activity)?.toString()
                }
            }
        activity.runOnUiThread(future)
        return try {
            future.get()
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            null
        } catch (e: ExecutionException) {
            Log.w("slint", "Failed to read the clipboard", e.cause)
            null
        }
    }

    fun set_clipboard(text: String) {
        activity.runOnUiThread {
            activity.getSystemService(ClipboardManager::class.java)
                ?.setPrimaryClip(ClipData.newPlainText(null, text))
        }
    }

    companion object {
        private fun sendInsets(
            window: Rect,
            safeArea: Rect,
            keyboard: Rect,
        ) {
            setInsets(
                window.top,
                window.left,
                window.bottom,
                window.right,
                safeArea.top,
                safeArea.left,
                safeArea.bottom,
                safeArea.right,
                keyboard.top,
                keyboard.left,
                keyboard.bottom,
                keyboard.right,
            )
        }

        @Suppress("DEPRECATION")
        private fun safeAreaPx(
            activity: Activity,
            fallbackInsets: WindowInsets? = null,
        ): Rect {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val source = fallbackInsets ?: activity.windowManager.currentWindowMetrics.windowInsets
                val safe: Insets =
                    source.getInsetsIgnoringVisibility(
                        WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
                    )
                return Rect(safe.left, safe.top, safe.right, safe.bottom)
            }
            val rootInsets = activity.window.decorView.rootWindowInsets ?: fallbackInsets ?: return Rect()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                rootInsets.displayCutout?.let { cutout ->
                    return Rect(
                        maxOf(rootInsets.stableInsetLeft, cutout.safeInsetLeft),
                        maxOf(rootInsets.stableInsetTop, cutout.safeInsetTop),
                        maxOf(rootInsets.stableInsetRight, cutout.safeInsetRight),
                        maxOf(rootInsets.stableInsetBottom, cutout.safeInsetBottom),
                    )
                }
            }
            return Rect(
                rootInsets.stableInsetLeft,
                rootInsets.stableInsetTop,
                rootInsets.stableInsetRight,
                rootInsets.stableInsetBottom,
            )
        }

        @Suppress("DEPRECATION")
        private fun applyLightSystemBars(
            window: Window,
            light: Boolean,
        ) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val mask =
                    WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                        WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                window.insetsController?.setSystemBarsAppearance(if (light) mask else 0, mask)
                return
            }
            val flags = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
            val decorView = window.decorView
            decorView.systemUiVisibility =
                if (light) {
                    decorView.systemUiVisibility or flags
                } else {
                    decorView.systemUiVisibility and flags.inv()
                }
        }

        @JvmStatic
        external fun updateText(
            text: String,
            cursorPosition: Int,
            anchorPosition: Int,
            preeditStart: Int,
            preeditEnd: Int,
        )

        @JvmStatic
        external fun updateSelection(
            cursorPosition: Int,
            anchorPosition: Int,
        )

        @JvmStatic
        external fun setNightMode(nightMode: Int)

        @JvmStatic
        external fun setFontScale(fontScale: Float)

        @JvmStatic
        external fun onBackInvoked()

        @JvmStatic
        external fun moveCursorHandle(
            id: Int,
            posX: Int,
            posY: Int,
        )

        @JvmStatic
        external fun popupMenuAction(id: Int)

        @JvmStatic
        external fun setInsets(
            windowTop: Int,
            windowLeft: Int,
            windowBottom: Int,
            windowRight: Int,
            safeAreaTop: Int,
            safeAreaLeft: Int,
            safeAreaBottom: Int,
            safeAreaRight: Int,
            keyboardTop: Int,
            keyboardLeft: Int,
            keyboardBottom: Int,
            keyboardRight: Int,
        )
    }
}
