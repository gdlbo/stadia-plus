#!/usr/bin/env python3
"""Minimal desktop GUI for the Stadia HID configuration protocol.

Requires: pip install hidapi
Run:      python stadia_gui.py
"""
import tkinter as tk
from tkinter import ttk, messagebox

from stadia_hid import Controller, PROFILES, STATUS


class App:
    def __init__(self, root):
        self.root = root
        self.ctrl = None
        root.title("Stadia Controller Settings")
        root.geometry("460x420")

        top = ttk.Frame(root, padding=10)
        top.pack(fill="x")
        self.status = ttk.Label(top, text="not connected")
        self.status.pack(side="left")
        ttk.Button(top, text="Connect", command=self.connect).pack(side="right")

        info = ttk.LabelFrame(root, text="Controller", padding=10)
        info.pack(fill="x", padx=10)
        self.info = ttk.Label(info, text="-", justify="left")
        self.info.pack(anchor="w")

        cfg = ttk.LabelFrame(root, text="Mode", padding=10)
        cfg.pack(fill="x", padx=10)
        self.profile = tk.StringVar()
        self.combo = ttk.Combobox(cfg, textvariable=self.profile, values=PROFILES,
                                  state="readonly")
        self.combo.pack(side="left", fill="x", expand=True)
        ttk.Button(cfg, text="Apply", command=self.apply_profile).pack(side="left", padx=6)

        btns = ttk.Frame(root, padding=10)
        btns.pack(fill="x")
        ttk.Button(btns, text="Save to flash", command=self.save).pack(side="left")
        ttk.Button(btns, text="Factory reset", command=self.reset).pack(side="left", padx=6)
        ttk.Button(btns, text="Reboot to SDP", command=self.sdp).pack(side="left")
        ttk.Button(btns, text="Refresh", command=self.refresh).pack(side="left", padx=6)

        self.log = tk.Text(root, height=8, state="disabled")
        self.log.pack(fill="both", expand=True, padx=10, pady=(0, 10))

    def msg(self, text):
        self.log.configure(state="normal")
        self.log.insert("end", text + "\n")
        self.log.see("end")
        self.log.configure(state="disabled")

    def connect(self):
        try:
            if self.ctrl:
                self.ctrl.close()
            self.ctrl = Controller().open()
            self.status.configure(text="connected")
            self.refresh()
        except Exception as e:
            messagebox.showerror("Connect", str(e))

    def refresh(self):
        if not self.ctrl:
            return
        try:
            info = self.ctrl.info()
            st = self.ctrl.settings()
            self.info.configure(text=(
                f"FW {info['fw'][0]}.{info['fw'][1]}  profile={info['profile']}  "
                f"NVM={'ok' if info['nvm_loaded'] else 'empty'}  "
                f"usb_xbox={info['usb_xbox']}\nload_rc={st['load_rc']}"))
            p = st["profile"]
            if 0 <= p < len(PROFILES):
                self.profile.set(PROFILES[p])
            self.msg(f"info: {info}")
        except Exception as e:
            self.msg(f"error: {e}")

    def apply_profile(self):
        if not self.ctrl:
            return
        name = self.profile.get()
        if name not in PROFILES:
            return
        try:
            op, p, st = self.ctrl.set_profile(PROFILES.index(name))
            self.msg(f"set profile '{name}': {STATUS.get(st, st)}")
            self.root.after(600, self.refresh)
        except Exception as e:
            self.msg(f"error: {e}")

    def save(self):
        if not self.ctrl:
            return
        try:
            op, p, st = self.ctrl.save()
            self.msg(f"save: {STATUS.get(st, st)}")
        except Exception as e:
            self.msg(f"error: {e}")

    def reset(self):
        if not self.ctrl:
            return
        if not messagebox.askyesno("Factory reset", "Erase stored settings?"):
            return
        try:
            op, p, st = self.ctrl.reset()
            self.msg(f"reset: {STATUS.get(st, st)}")
            self.refresh()
        except Exception as e:
            self.msg(f"error: {e}")

    def sdp(self):
        if not self.ctrl:
            return
        if not messagebox.askyesno(
            "Update mode",
            "Reboot the controller into SDP (firmware update)?\n"
            "It will re-enumerate as 1fc9:0135.",
        ):
            return
        try:
            op, p, st = self.ctrl.enter_sdp()
            ok = st in (-1, 0)
            self.msg("SDP: " + ("entering serial download" if ok else STATUS.get(st, st)))
            self.status.configure(text="SDP (update mode)")
            self.ctrl = None
        except Exception as e:
            self.msg(f"error: {e}")


if __name__ == "__main__":
    root = tk.Tk()
    App(root)
    root.mainloop()
