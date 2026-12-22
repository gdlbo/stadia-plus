import {
  OP, CAP, KEY, DEFAULT_RECORD, PROFILES,
  CONFIG_FILTERS, SDP_ID, FLASHLOADER_ID, REPORT_ID,
  requestFrame, parseResponse, responseMatches, parseInfo, parseBuild,
  parseBuildStamp, parseTelemetry, parseRecord, recordWrite, recordValid,
  exportRecord, importRecord, parseOptions, statusName, validateImage,
} from './protocol.js';
import { WebHidTransport, loadFlashloader, Flashloader, sdpUnlockState } from './flasher.js';

const $ = id => document.getElementById(id);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const APP_URL = 'https://github.com/gdlbo/stadia-plus/releases';
const UNLOCK_GUIDE_URL = 'https://github.com/gdlbo/stadia-plus/blob/main/docs/install-firmware.md';

// ------------------------------------------------------------------ icons
const ICONS = {
  flash: '<path d="M13 2.5 4.5 13.5h5.7L9.5 21.5 18 10.5h-5.7z"/>',
  tune: '<path d="M4 7h9M17 7h3M4 12h3M11 12h9M4 17h11M19 17h1"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="17" r="2"/>',
  layers: '<path d="m12 3 9 5-9 5-9-5z"/><path d="m3 13 9 5 9-5"/>',
  gamepad: '<path d="M7 8h10a5 5 0 0 1 5 5v1.5a3 3 0 0 1-5.4 1.8L15 14.5H9l-1.6 1.8A3 3 0 0 1 2 14.5V13a5 5 0 0 1 5-5z"/><path d="M7.5 11v3M6 12.5h3"/><circle cx="16" cy="11.5" r=".6" fill="currentColor"/><circle cx="18.2" cy="13.7" r=".6" fill="currentColor"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r=".7" fill="currentColor"/>',
  warning: '<path d="M12 4 2.8 20h18.4z"/><path d="M12 10v4.5"/><circle cx="12" cy="17.2" r=".7" fill="currentColor"/>',
  upload: '<path d="M12 16V4.5M6.5 9.5 12 4l5.5 5.5"/><path d="M4 19.5h16"/>',
  chevron: '<path d="m9 5 7 7-7 7"/>',
  'chevron-down': '<path d="m5 9 7 7 7-7"/>',
  check: '<path d="m4.5 12.5 5 5 10-11"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2.5M12 19v2.5M2.5 12H5M19 12h2.5M5 5l1.8 1.8M17.2 17.2 19 19M19 5l-1.8 1.8M6.8 17.2 5 19"/>',
  moon: '<path d="M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z"/>',
  file: '<path d="M7 3h7l4 4v14H7z"/><path d="M14 3v4h4"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.5 2.6 3.8 5.7 3.8 9S14.5 18.4 12 21c-2.5-2.6-3.8-5.7-3.8-9S9.5 5.6 12 3z"/>',
  download: '<path d="M12 4v11M6.5 10.5 12 16l5.5-5.5"/><path d="M4 20h16"/>',
  copy: '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
  terminal: '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="m7 9 3.5 3L7 15M13 16h4"/>',
  bluetooth: '<path d="m7 8 10 8-5 4V4l5 4L7 16"/>',
  offline: '<path d="M5 12.5a10 10 0 0 1 14 0M8.5 16a5.5 5.5 0 0 1 7 0"/><circle cx="12" cy="19.5" r=".8" fill="currentColor"/><path d="M4 4l16 16"/>',
  unlock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V7a4 4 0 0 1 7.8-1.3"/><circle cx="12" cy="15.5" r="1.2"/>',
  devices: '<rect x="2.5" y="5" width="13" height="10" rx="2"/><path d="M6 19h6M9 15v4"/><rect x="17" y="9" width="4.5" height="10" rx="1.5"/>',
};
const icon = name => `<svg viewBox="0 0 24 24" aria-hidden="true">${ICONS[name] || ''}</svg>`;
document.querySelectorAll('[data-icon]').forEach(el => { el.innerHTML = icon(el.dataset.icon); });

// ------------------------------------------------------------------ i18n
const STRINGS = {
  en: {
    tabOverview:'Overview', tabFlash:'Firmware', tabTuning:'Tuning', tabProfiles:'Profiles', tabTest:'Test',
    navFeatures:'Features', navApps:'Apps', navTest:'Input test', logLabel:'Event log',
    mobileTitle:'Use the Stadia+ app',
    mobileBody:'The web version works only in browsers on a PC. To manage the controller from your phone, install the Stadia+ app — it works over Bluetooth and USB',
    mobileBodyIos:'The web version works only in browsers on a PC. The Stadia+ app is available for Android, Windows and Linux',
    mobileCta:'Download the app',
    logBtn:'Log', logTitle:'Event log', logCopy:'Copy', logClear:'Clear', logCopied:'Log copied',
    notConnected:'Not connected', sdpMode:'Flashing mode (SDP)', connectedUsb:'Connected · USB HID',
    unsupportedTitle:'Open this page in Chrome, Edge, Opera or Brave',
    unsupportedBody:'This browser cannot talk to the controller over USB. Open the page in a desktop Chromium browser — Chrome, Edge, Opera or Brave — and connect the controller with a cable',
    openInputTest:'Open input test',
    unsupportedApps:'Bluetooth settings are available in the Stadia+ apps; bootloader unlocking is done only from the desktop app (Windows and Linux)',
    heroTitle:'Stadia+ for Google Stadia Controller',
    heroBody:'Switch emulation modes, tune the sticks and triggers, and update the firmware right in the browser over USB',
    connectBtn:'Connect controller', connectSdpBtn:'Already in flashing mode',
    featuresTitle:'Features',
    featureModesTitle:'Emulation modes', featureModesBody:'Xbox, DualSense and Stadia profiles for Windows, Linux, Steam and Android, plus Switch Pro mode for Nintendo Switch (including OLED)',
    featureTuningTitle:'Controller tuning', featureTuningBody:'Dead zones, stick response curves, trigger range, rumble strength, turbo and LED brightness',
    featureFlashTitle:'Firmware updates', featureFlashBody:'Install and update Stadia+ firmware right from this page, without third-party tools',
    featureTestTitle:'Input test', featureTestBody:'Check the sticks, triggers and every button in real time — works without a WebHID connection',
    appsTitle:'Apps for Android, Windows and Linux',
    appsSubtitle:'For standalone use without a browser and for Bluetooth setup',
    appReason1Title:'Bluetooth control', appReason1Body:'Change profiles, dead zones and rumble without a cable, from your phone or PC',
    appReason2Title:'Works without a browser', appReason2Body:'Does not depend on Chromium or the internet — runs locally like a regular app',
    appReason3Title:'Controller unlocking', appReason3Body:'If the gamepad still runs stock Google firmware, the desktop app (Windows and Linux) unlocks it for Stadia+; Android and web only check the status',
    appReason4Title:'One controller for every device', appReason4Body:'Set it up for your PC, Steam Deck, Nintendo Switch and phone',
    downloadGithub:'Download on GitHub',
    ccProfile:'Profile', ccFirmware:'Firmware', ccBattery:'Battery',
    reconnect:'Reconnect', disconnect:'Disconnect',
    charging:'charging',
    unlockCheckTitle:'Bootloader status',
    unlockCheckBody:'This tells you whether Stadia+ can be installed on the controller, or whether it first needs unlocking from the desktop app (Windows or Linux). The check takes a moment and reboots the controller',
    moreDetails:'Details',
    unlockCheckDetails:'The status is read in flashing mode: an unlocked controller reports as FR Blank and accepts Stadia+; a locked one reports as SP/SE Blank and only accepts the official Google firmware',
    unlockCheckNote:'The check reboots the controller into flashing mode; leaving it requires removing power completely — replugging USB alone does not exit it',
    unlockCheckReboot:'Reboot to flashing mode and check', unlockCheckPick:'Pick flashing-mode device and check',
    unlockCheckingPick:'The controller rebooted. Now pick the flashing-mode device (1fc9:0135) to read its status',
    unlockResultUnlocked:'Unlocked — Stadia+ can be installed here',
    unlockResultLocked:'Locked — unlock the controller first from the Stadia+ desktop app (Windows or Linux), then come back here',
    unlockResultUnknown:'Could not determine the bootloader status from the device name. Check it in the Stadia+ desktop app (Windows or Linux)',
    unlockApp:'Stadia+ app', unlockGuide:'Unlock guide', unlockDetected:'Detected in flashing mode as',
    flashWarn:'Do not unplug the cable or close this tab until writing finishes. A locked controller only accepts the official Google firmware — for Stadia+, unlock it first from the desktop app (Windows or Linux)',
    flashPrep:'1. Prepare files', flashProcess:'2. Flashing process',
    flashImage:'Firmware image (.bin)', dropImageTitle:'Drop a .bin file here',
    dropImageBody:'or click to choose — the image is validated before anything is written',
    flashAdvanced:'Flashloader files (required, 3)',
    dropFlashloaderTitle:'Drop all 3 flashloader files here',
    dropFlashloaderBody:'or click to choose — files are recognised by name',
    flashloaderHintTitle:'Where do I get these files?',
    flashAdvancedBody:'They live in firmware/tools/stadiatool/data/ in the stadia-plus repository. The browser does not keep them between reloads, so keep them nearby',
    fileLoaded:'Loaded', fileMissing:'Not chosen', replace:'Replace file', flashloaderReady:'Flashloader files ready (3/3)', editFiles:'Change', bytesUnit:'B', copySha:'Copy SHA-256', shaCopied:'SHA-256 copied',
    customImage:'Custom image, not in the catalog', slot:'Slot',
    flashRisk:'I understand this is experimental and I flash at my own risk',
    missingImage:'firmware image', missingFlashloader:'flashloader files', missingRisk:'risk confirmation',
    flashMissingPrefix:'Still needed:', flashReady:'Everything is ready — start with step 1 or 2',
    stageUpdate:'Enter flashing mode', stageUpdateBody:'The controller reboots and reappears as a new USB device',
    stageUpdateBtn:'Reboot',
    stageSdp:'Load the flashloader', stageSdpBody:'Pick the flashing-mode device (1fc9:0135) in the browser chooser',
    stageSdpBtn:'Pick device',
    stageFlashloader:'Write the firmware', stageFlashloaderBody:'Pick the flashloader (15a2:0073), then erase and write run automatically',
    stageFlashloaderBtn:'Pick and flash',
    stageWrite:'Erase, write and restart',
    phaseErasing:'Erasing', phaseWriting:'Writing', phaseDetecting:'Detecting hardware',
    phaseBootloader:'Writing bootloader region', phaseRestarting:'Restarting',
    flashDone:'Done. The controller restarted — reconnect it from the overview',
    tuningProfile:'Profile', tuningLoad:'Load from controller', tuningDefaults:'Defaults',
    cardSticks:'Sticks', cardTriggers:'Triggers (LT / RT)', cardResponse:'Response and power', cardTurboRemap:'Turbo and remap',
    dzLeft:'Left deadzone', dzRight:'Right deadzone', dzOuter:'Outer deadzone', dzAnti:'Anti-deadzone',
    dzShape:'Deadzone shape', shapeRadial:'Radial', shapeAxial:'Axial',
    curveLeft:'Left curve', curveRight:'Right curve',
    curveLinear:'Linear', curveSoft:'Soft', curveAggressive:'Aggressive',
    trigLow:'Trigger low', trigHigh:'Trigger high', trigDigital:'Digital trigger point',
    led:'LED brightness', rumble:'Rumble strength', rumbleTest:'Test',
    idle:'Idle timeout (min)', idleLinked:'Idle while connected (min)',
    turboRate:'Turbo rate', turboButtons:'Turbo buttons', remap:'Button remap', stickFlags:'Stick options',
    invertLX:'Invert LX', invertLY:'Invert LY', invertRX:'Invert RX', invertRY:'Invert RY', swapSticks:'Swap sticks',
    previewTitle:'Settings preview', previewCurve:'Response curve', previewTrigger:'Trigger range',
    tuningShareTitle:'Share, calibrate, options', tuningExport:'Export', tuningImport:'Import',
    calibrate:'Calibrate center', rangeStart:'Range: start', rangeFinish:'Range: finish', rangeCancel:'Range: cancel',
    optBattery:'Low-battery alert', optDebug:'Debug console',
    unsavedChanges:'Unsaved changes', revert:'Revert', tuningApply:'Apply', tuningSave:'Save to flash',
    savedToast:'Saved to flash', appliedToast:'Tuning applied', connectedToast:'Controller connected',
    profilesBody:'Switching a profile re-enumerates the controller over USB — reconnect it in the browser afterwards. Each profile has its own Bluetooth pairing and tuning',
    profileActive:'Active', profilePick:'Select',
    profileDetails:[
      'Switch Pro layout · Classic Bluetooth · No USB audio',
      'Xbox BLE identity · XUSB input · Settings over BLE',
      'Stadia Classic HID · Settings over USB · USB audio',
      'Stadia BLE HID · Settings over BLE · USB audio',
      'DualSense-compatible input · Classic Bluetooth · USB audio',
    ],
    resetTitle:'Reset controller settings',
    resetBody:'Profiles, tuning and calibration return to defaults. Firmware and pairing are not touched',
    factoryReset:'Reset settings', resetConfirmTitle:'Reset all settings?',
    resetConfirmBody:'Profiles, tuning and calibration will return to defaults',
    cancel:'Cancel', resetConfirm:'Reset',
    testHint:'Press any button on the controller so the browser can see it',
    digitalButtons:'Digital buttons', leftStick:'Left stick', rightStick:'Right stick',
    testStateTitle:'State', testNoPresses:'No buttons pressed', testPressed:'Pressed',
    footerDisclaimer:'Open experimental project, not affiliated with Google, Nintendo, Microsoft or Sony',
    themeLight:'Light theme', themeDark:'Dark theme',
    btnNames:['A','B','X','Y','LB','RB','LT','RT','Options','Menu','Assistant','Capture','L3','R3','D-Up','D-Down','D-Left'],
  },
  ru: {
    tabOverview:'Обзор', tabFlash:'Прошивка', tabTuning:'Тюнинг', tabProfiles:'Профили', tabTest:'Тест',
    navFeatures:'Возможности', navApps:'Приложения', navTest:'Тест ввода', logLabel:'Журнал событий',
    mobileTitle:'Используйте приложение Stadia+',
    mobileBody:'Веб-версия работает только в браузерах на ПК. Для управления контроллером с телефона установите приложение Stadia+ — оно работает по Bluetooth и USB',
    mobileBodyIos:'Веб-версия работает только в браузерах на ПК. Приложение Stadia+ доступно для Android, Windows и Linux',
    mobileCta:'Установить приложение',
    logBtn:'Лог', logTitle:'Журнал событий', logCopy:'Копировать', logClear:'Очистить', logCopied:'Лог скопирован',
    notConnected:'Не подключён', sdpMode:'Режим прошивки (SDP)', connectedUsb:'Подключён · USB HID',
    unsupportedTitle:'Откройте страницу в Chrome, Edge, Opera или Brave',
    unsupportedBody:'Этот браузер не умеет общаться с контроллером по USB. Откройте страницу в десктопном Chromium-браузере — Chrome, Edge, Opera или Brave — и подключите контроллер кабелем',
    openInputTest:'Открыть тест ввода',
    unsupportedApps:'Настройки по Bluetooth доступны в приложениях Stadia+, а разблокировка загрузчика делается только из десктопного приложения (Windows и Linux)',
    heroTitle:'Stadia+ для Google Stadia Controller',
    heroBody:'Переключайте режимы эмуляции, настраивайте стики с триггерами и обновляйте прошивку прямо в браузере по USB',
    connectBtn:'Подключить контроллер', connectSdpBtn:'Уже в режиме прошивки',
    featuresTitle:'Возможности',
    featureModesTitle:'Режимы эмуляции', featureModesBody:'Профили Xbox, DualSense и Stadia для Windows, Linux, Steam и Android, а также режим Switch Pro для Nintendo Switch (включая OLED)',
    featureTuningTitle:'Тюнинг контроллера', featureTuningBody:'Мёртвые зоны, кривые отклика стиков, рабочий диапазон триггеров, сила вибрации, турбо и яркость LED',
    featureFlashTitle:'Обновление прошивки', featureFlashBody:'Установка и обновление прошивки Stadia+ прямо со страницы без сторонних утилит',
    featureTestTitle:'Тест ввода', featureTestBody:'Проверка стиков, триггеров и всех кнопок в реальном времени — работает без подключения по WebHID',
    appsTitle:'Приложения для Android, Windows и Linux',
    appsSubtitle:'Для автономной работы без браузера и настройки по Bluetooth',
    appReason1Title:'Управление по Bluetooth', appReason1Body:'Меняйте профили, мёртвые зоны и вибрацию без кабеля с телефона или ПК',
    appReason2Title:'Работа без браузера', appReason2Body:'Не зависит от Chromium и интернета — запускается локально как обычное приложение',
    appReason3Title:'Разблокировка контроллера', appReason3Body:'Если на геймпаде стоит заводская прошивка Google, десктопное приложение (Windows и Linux) разблокирует его для Stadia+; Android и веб только проверяют статус',
    appReason4Title:'Один контроллер для всех устройств', appReason4Body:'Удобно настраивать под ПК, Steam Deck, Nintendo Switch и телефон',
    downloadGithub:'Скачать на GitHub',
    ccProfile:'Профиль', ccFirmware:'Прошивка', ccBattery:'Батарея',
    reconnect:'Переподключить', disconnect:'Отключить',
    charging:'заряжается',
    unlockCheckTitle:'Статус загрузчика',
    unlockCheckBody:'Проверка покажет, можно ли ставить Stadia+ на контроллер, или его сначала нужно разблокировать из десктопного приложения (Windows или Linux). Займёт минуту, контроллер перезагрузится',
    moreDetails:'Подробнее',
    unlockCheckDetails:'Статус читается в режиме прошивки: разблокированный контроллер определяется как FR Blank и принимает Stadia+; заблокированный — как SP/SE Blank и принимает только официальную прошивку Google',
    unlockCheckNote:'Проверка переводит контроллер в режим прошивки; выход из него возможен только полным отключением питания — простое переподключение USB не выводит',
    unlockCheckReboot:'Перезагрузить в режим прошивки и проверить', unlockCheckPick:'Выбрать устройство прошивки и проверить',
    unlockCheckingPick:'Контроллер перезагрузился. Теперь выберите устройство режима прошивки (1fc9:0135), чтобы прочитать статус',
    unlockResultUnlocked:'Разблокирован — можно ставить Stadia+ прямо здесь',
    unlockResultLocked:'Заблокирован — сначала разблокируйте контроллер из десктопного приложения Stadia+ (Windows или Linux), затем возвращайтесь сюда',
    unlockResultUnknown:'Не удалось определить статус загрузчика по имени устройства. Проверьте его в десктопном приложении Stadia+ (Windows или Linux)',
    unlockApp:'Приложение Stadia+', unlockGuide:'Гайд по разблокировке', unlockDetected:'Определено в режиме прошивки как',
    flashWarn:'Не отключайте кабель и не закрывайте вкладку до конца записи. Заблокированный контроллер примет только официальную прошивку Google — для Stadia+ сначала разблокируйте его из десктопного приложения (Windows или Linux)',
    flashPrep:'1. Подготовка файлов', flashProcess:'2. Процесс прошивки',
    flashImage:'Образ прошивки (.bin)', dropImageTitle:'Перетащите файл .bin сюда',
    dropImageBody:'или нажмите, чтобы выбрать — образ проверяется до записи',
    flashAdvanced:'Файлы flashloader (обязательно, 3 шт.)',
    dropFlashloaderTitle:'Перетащите все 3 файла flashloader сюда',
    dropFlashloaderBody:'или нажмите, чтобы выбрать — файлы распознаются по имени',
    flashloaderHintTitle:'Где взять эти файлы?',
    flashAdvancedBody:'Они лежат в firmware/tools/stadiatool/data/ в репозитории stadia-plus. Браузер не сохраняет их между перезагрузками, держите их под рукой',
    fileLoaded:'Загружен', fileMissing:'Не выбран', replace:'Заменить файл', flashloaderReady:'Файлы flashloader готовы (3/3)', editFiles:'Изменить', bytesUnit:'Б', copySha:'Копировать SHA-256', shaCopied:'SHA-256 скопирован',
    customImage:'Свой образ, не из каталога', slot:'Слот',
    flashRisk:'Понимаю, что это экспериментально, прошиваю на свой страх и риск',
    missingImage:'образ прошивки', missingFlashloader:'файлы flashloader', missingRisk:'подтверждение риска',
    flashMissingPrefix:'Ещё нужно:', flashReady:'Всё готово — начните с шага 1 или 2',
    stageUpdate:'Вход в режим прошивки', stageUpdateBody:'Контроллер перезагрузится и появится как новое USB-устройство',
    stageUpdateBtn:'Перезагрузить',
    stageSdp:'Загрузка flashloader', stageSdpBody:'Выберите устройство режима прошивки (1fc9:0135) в окне браузера',
    stageSdpBtn:'Выбрать устройство',
    stageFlashloader:'Запись прошивки', stageFlashloaderBody:'Выберите flashloader (15a2:0073), далее стирание и запись пойдут автоматически',
    stageFlashloaderBtn:'Выбрать и прошить',
    stageWrite:'Стирание, запись и перезапуск',
    phaseErasing:'Стирание', phaseWriting:'Запись', phaseDetecting:'Определение железа',
    phaseBootloader:'Запись области загрузчика', phaseRestarting:'Перезапуск',
    flashDone:'Готово. Контроллер перезапустился — подключите его заново в обзоре',
    tuningProfile:'Профиль', tuningLoad:'Загрузить с контроллера', tuningDefaults:'По умолчанию',
    cardSticks:'Стики', cardTriggers:'Триггеры (LT / RT)', cardResponse:'Отклик и питание', cardTurboRemap:'Турбо и ремап',
    dzLeft:'Мёртвая зона слева', dzRight:'Мёртвая зона справа', dzOuter:'Внешняя мёртвая зона', dzAnti:'Анти-мёртвая зона',
    dzShape:'Форма мёртвой зоны', shapeRadial:'Радиальная', shapeAxial:'Осевая',
    curveLeft:'Кривая слева', curveRight:'Кривая справа',
    curveLinear:'Линейная', curveSoft:'Мягкая', curveAggressive:'Агрессивная',
    trigLow:'Триггер низ', trigHigh:'Триггер верх', trigDigital:'Цифровая точка триггера',
    led:'Яркость LED', rumble:'Сила вибрации', rumbleTest:'Тест',
    idle:'Таймаут простоя (мин)', idleLinked:'Простой подключённого (мин)',
    turboRate:'Скорость турбо', turboButtons:'Кнопки турбо', remap:'Переназначение кнопок', stickFlags:'Опции стиков',
    invertLX:'Инверсия LX', invertLY:'Инверсия LY', invertRX:'Инверсия RX', invertRY:'Инверсия RY', swapSticks:'Поменять стики',
    previewTitle:'Предпросмотр настроек', previewCurve:'Кривая отклика', previewTrigger:'Диапазон триггера',
    tuningShareTitle:'Код настроек, калибровка, опции', tuningExport:'Экспорт', tuningImport:'Импорт',
    calibrate:'Калибровка центра', rangeStart:'Диапазон: старт', rangeFinish:'Диапазон: готово', rangeCancel:'Диапазон: отмена',
    optBattery:'Оповещение о разряде', optDebug:'Отладочная консоль',
    unsavedChanges:'Есть несохранённые изменения', revert:'Отменить', tuningApply:'Применить', tuningSave:'Сохранить во флеш',
    savedToast:'Сохранено во флеш', appliedToast:'Тюнинг применён', connectedToast:'Контроллер подключён',
    profilesBody:'При смене профиля контроллер переподключается по USB — после перезапуска подключите его снова в окне браузера. У каждого профиля свой Bluetooth-пейринг и тюнинг',
    profileActive:'Активен', profilePick:'Выбрать',
    profileDetails:[
      'Раскладка Switch Pro · Классический Bluetooth · Без USB-аудио',
      'Идентификация Xbox BLE · Ввод XUSB · Настройки по BLE',
      'HID Stadia Classic · Настройки по USB · USB-аудио',
      'HID Stadia BLE · Настройки по BLE · USB-аудио',
      'Совместимый ввод DualSense · Классический Bluetooth · USB-аудио',
    ],
    resetTitle:'Сброс настроек контроллера',
    resetBody:'Профили, тюнинг и калибровка вернутся к значениям по умолчанию. Прошивка и пейринг не трогаются',
    factoryReset:'Сбросить настройки', resetConfirmTitle:'Сбросить все настройки?',
    resetConfirmBody:'Профили, тюнинг и калибровка вернутся к значениям по умолчанию',
    cancel:'Отмена', resetConfirm:'Сбросить',
    testHint:'Нажмите любую кнопку на контроллере, чтобы браузер его увидел',
    digitalButtons:'Цифровые кнопки', leftStick:'Левый стик', rightStick:'Правый стик',
    testStateTitle:'Состояние', testNoPresses:'Нажатий нет', testPressed:'Нажато',
    footerDisclaimer:'Открытый экспериментальный проект, не аффилирован с Google, Nintendo, Microsoft и Sony',
    themeLight:'Светлая тема', themeDark:'Тёмная тема',
    btnNames:['A','B','X','Y','LB','RB','LT','RT','Options','Menu','Assistant','Capture','L3','R3','Вверх','Вниз','Влево'],
  },
};

let lang = localStorage.getItem('stadia-lang')
  || (navigator.language?.toLowerCase().startsWith('ru') ? 'ru' : 'en');
const t = key => STRINGS[lang][key] ?? STRINGS.en[key] ?? key;
const escapeHtml = s => String(s).replace(/[&<>"']/g, c => ({
  '&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;' }[c]));
const fmtBytes = n => n.toLocaleString(lang === 'ru' ? 'ru-RU' : 'en-US').replace(/,/g, ' ');
const fmtSize = n => `${fmtBytes(n)} ${t('bytesUnit')}`;
const fmtMB = n => `${(n / 1e6).toFixed(2).replace('.', lang === 'ru' ? ',' : '.')} ${lang === 'ru' ? 'МБ' : 'MB'}`;

// ------------------------------------------------------------------ state
const isIos = /iPhone|iPad|iPod/i.test(navigator.userAgent);
const isMobile = navigator.userAgentData?.mobile === true
  || /Android|iPhone|iPad|iPod|Mobile/i.test(navigator.userAgent);
const supported = !isMobile && 'hid' in navigator && window.isSecureContext;
const state = {
  device: null, info: null, build: null, telemetryTimer: null, battery: null,
  image: null, imageBytes: null,
  files: { flashloader: null, fcbVendor: null, fcbW25q: null },
  flashing: false, wakeLock: null, flashStage: 'sdp', flashError: false,
  record: new Uint8Array(DEFAULT_RECORD), savedRecord: new Uint8Array(DEFAULT_RECORD),
  tuningProfile: 2, unlockStatus: 'unknown', unlockProduct: '', awaitingUnlockCheck: false,
  tab: null, logCount: 0, logErrors: 0, flashloaderExpanded: false,
};

// ------------------------------------------------------------------ toast / log
function toast(message) {
  const el = document.createElement('div');
  el.className = 'toast'; el.textContent = message;
  $('toasts').append(el);
  setTimeout(() => el.remove(), 3000);
}
function log(message, level) {
  if (!level) {
    const m = String(message).toLowerCase();
    level = /fail|error|rejected|invalid|unknown|no reply|timed out/.test(m) ? 'error'
      : /locked|warn|expected/.test(m) ? 'warn'
      : /ok|complete|loaded|connected|applied|saved|done/.test(m) ? 'ok' : '';
  }
  const time = new Date().toLocaleTimeString(lang === 'ru' ? 'ru-RU' : 'en-GB');
  const line = document.createElement('div');
  line.innerHTML = `<span class="log-time">[${time}]</span> <span class="log-${level}">${escapeHtml(message)}</span>`;
  const logEl = $('log');
  logEl.append(line);
  logEl.scrollTop = logEl.scrollHeight;
  state.logCount++;
  if (level === 'error') state.logErrors++;
  const badge = $('log-badge');
  badge.hidden = false;
  badge.textContent = state.logErrors ? '!' : String(state.logCount);
  badge.classList.toggle('has-error', state.logErrors > 0);
}
function openDrawer(open) {
  $('log-drawer').classList.toggle('open', open);
  $('log-drawer').setAttribute('aria-hidden', String(!open));
  $('drawer-scrim').hidden = !open;
  if (open) { state.logCount = 0; state.logErrors = 0; $('log-badge').hidden = true; }
}
$('log-open').onclick = () => openDrawer(true);
$('log-close').innerHTML = icon('x');
$('log-close').onclick = () => openDrawer(false);
$('drawer-scrim').onclick = () => openDrawer(false);
$('log-clear').onclick = () => { $('log').innerHTML = ''; };
$('log-copy').onclick = async () => {
  await navigator.clipboard?.writeText($('log').innerText);
  toast(t('logCopied'));
};

// ------------------------------------------------------------------ dialog
let dialogResolve = null;
function confirmDialog(title, body, confirmLabel) {
  $('dialog-title').textContent = title;
  $('dialog-body').textContent = body;
  $('dialog-cancel').textContent = t('cancel');
  $('dialog-confirm').textContent = confirmLabel;
  $('dialog-scrim').hidden = false;
  $('dialog-confirm').focus();
  return new Promise(r => { dialogResolve = r; });
}
function closeDialog(value) {
  $('dialog-scrim').hidden = true;
  dialogResolve?.(value); dialogResolve = null;
}
$('dialog-cancel').onclick = () => closeDialog(false);
$('dialog-confirm').onclick = () => closeDialog(true);
$('dialog-scrim').onclick = e => { if (e.target === e.currentTarget) closeDialog(false); };
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape') return;
  if (!$('dialog-scrim').hidden) closeDialog(false);
  else if ($('log-drawer').classList.contains('open')) openDrawer(false);
  document.querySelectorAll('.dropdown-menu').forEach(m => { m.hidden = true; });
});

// ------------------------------------------------------------------ theme / lang
function renderTheme() {
  const dark = document.documentElement.dataset.theme !== 'light';
  $('theme-toggle').innerHTML = icon(dark ? 'sun' : 'moon');
  $('theme-toggle').title = t(dark ? 'themeLight' : 'themeDark');
}
$('theme-toggle').onclick = () => {
  const next = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
  document.documentElement.dataset.theme = next;
  localStorage.setItem('stadia-theme', next);
  renderTheme();
};
function applyLang() {
  document.documentElement.lang = lang;
  document.querySelectorAll('[data-i18n]').forEach(el => { el.textContent = t(el.dataset.i18n); });
  $('lang-toggle').textContent = lang.toUpperCase();
  $('log-open').title = t('logLabel');
  $('log-open').setAttribute('aria-label', t('logLabel'));
  $('mobile-body').textContent = t(isIos ? 'mobileBodyIos' : 'mobileBody');
  renderTheme(); renderCapabilities(); renderStatus(); renderUnlock();
  renderProfiles(); buildTuningControls(); syncTuningControls();
  profileDropdown?.setOptions(PROFILES, state.tuningProfile);
  renderChecklist(); renderImageCard(); refreshFlash();
  renderButtonsGrid();
}
$('lang-toggle').onclick = () => {
  lang = lang === 'ru' ? 'en' : 'ru';
  localStorage.setItem('stadia-lang', lang); applyLang();
};

// ------------------------------------------------------------------ caps
function renderCapabilities() {
  // Support is checked quietly: the landing shows no API names, and an
  // unsuitable desktop browser gets the plain unsupported screen instead.
  $('unsupported-test').hidden = !('getGamepads' in navigator);
}

// ------------------------------------------------------------------ navigation
const TABS = ['overview', 'flash', 'tuning', 'profiles', 'test'];
function renderChrome() {
  const working = !!state.tab && supported;
  document.querySelector('.topbar').classList.toggle('working', working);
  $('landing-nav').hidden = working || !supported;
  $('tabs').hidden = !working;
  $('status-pill').hidden = !working;
  $('log-open').hidden = !working;
}
addEventListener('scroll', () => {
  document.querySelector('.topbar').classList.toggle('scrolled', scrollY > 4);
}, { passive: true });
function showTab(tab) {
  state.tab = tab;
  $('view-home').hidden = !!tab;
  renderChrome();
  for (const name of TABS) {
    $(`tab-${name}`).hidden = name !== tab;
    document.querySelector(`[data-tab="${name}"]`)
      .setAttribute('aria-selected', String(name === tab));
  }
  for (const name of ['overview', 'tuning', 'profiles']) {
    document.querySelector(`[data-tab="${name}"]`).disabled = !state.device;
  }
  if (tab === 'test') startGamepadLoop(); else stopGamepadLoop();
  window.scrollTo({ top: 0 });
}
document.querySelectorAll('[data-tab]').forEach(btn =>
  btn.onclick = () => showTab(btn.dataset.tab));
document.querySelectorAll('[data-goto]').forEach(btn =>
  btn.onclick = () => showTab(btn.dataset.goto));
$('brand').onclick = e => { e.preventDefault(); if (!state.device && supported) showTab(null); };
$('feature-test').onclick = () => showTab('test');
$('nav-test').onclick = () => showTab('test');
document.querySelectorAll('[data-scroll]').forEach(btn => {
  btn.onclick = () => $(btn.dataset.scroll)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
});
$('unsupported-test').onclick = () => {
  const host = $('unsupported-test-host');
  host.append($('tab-test'));
  $('tab-test').hidden = false;
  startGamepadLoop();
  $('tab-test').scrollIntoView({ behavior: 'smooth' });
};

function renderStatus() {
  const dot = $('status-dot'), text = $('status-text');
  if (state.device) {
    dot.className = 'status-dot ok';
    const profile = state.info ? PROFILES[state.info.profile] : 'Stadia';
    text.textContent = state.battery != null ? `${profile} · ${state.battery}%` : profile;
  } else if (state.awaitingUnlockCheck || state.flashStage !== 'update' && state.tab === 'flash' && state.unlockProduct) {
    dot.className = 'status-dot warn';
    text.textContent = t('sdpMode');
  } else {
    dot.className = 'status-dot';
    text.textContent = t('notConnected');
  }
}
$('status-pill').onclick = () => {
  if (state.device) disconnect();
  else connect();
};

// ------------------------------------------------------------------ protocol
async function command(op, payload = new Uint8Array(0), { taggedSave = false } = {}) {
  const device = state.device;
  if (!device) throw new Error('not connected');
  const { request, tag } = requestFrame(op, payload, taggedSave);
  const single = [OP.CALIBRATE, OP.TEST_RUMBLE, OP.SAVE, OP.RESET, OP.SDP].includes(op);
  const attempts = single ? 1 : 3;
  const replyMs = (op === OP.SAVE || op === OP.RESET) ? 900 : 150;
  for (let attempt = 0; attempt < attempts; attempt++) {
    await device.sendFeatureReport(REPORT_ID, request);
    await sleep(6);
    const deadline = Date.now() + replyMs;
    while (Date.now() < deadline) {
      const view = await device.receiveFeatureReport(REPORT_ID);
      const bytes = new Uint8Array(view.buffer, view.byteOffset, view.byteLength);
      const data = bytes.length > 64 && bytes[0] === REPORT_ID ? bytes.slice(1, 65) : bytes.slice(0, 64);
      try {
        const r = parseResponse(data);
        if (responseMatches(r, op, tag)) return r;
      } catch { /* stale frame */ }
      await sleep(2);
    }
  }
  throw new Error(`no reply for op 0x${op.toString(16).padStart(2, '0')}`);
}
async function checked(op, payload, opts) {
  const r = await command(op, payload, opts);
  if (r.status !== 0) throw new Error(statusName(r.status));
  return r.payload;
}
const supports = cap => !!state.build && (state.build.capabilities & cap) === cap;

async function pickDevice(filters) {
  const devices = await navigator.hid.requestDevice({ filters });
  if (!devices.length) return null;
  const device = devices[0];
  if (!device.opened) await device.open();
  return device;
}

async function refreshCard() {
  const info = parseInfo(await checked(OP.INFO));
  if (!info || info.proto !== 1 || !info.profileCount || info.profile >= info.profileCount) {
    throw new Error('invalid INFO reply');
  }
  state.info = info;
  try { state.build = parseBuild(await checked(OP.BUILD)); } catch { state.build = null; }
  $('cc-name').textContent = state.device.productName || 'Stadia Controller';
  $('cc-profile').textContent = PROFILES[info.profile] || `#${info.profile}`;
  const stamp = state.build && parseBuildStamp(state.build.id);
  $('cc-firmware').textContent = stamp ? stamp.version : `${info.fw[0]}.${info.fw[1]}`;
  $('cc-firmware-sub').textContent = stamp ? `${stamp.commit} · ${stamp.built}` : '';
  $('cc-firmware').title = stamp ? `${stamp.version} · ${stamp.commit} · ${stamp.built}` : '';
  $('cc-badge').textContent = t('connectedUsb');
  state.tuningProfile = info.profile;
  profileDropdown?.setValue(info.profile);
  $('options-row').hidden = !supports(CAP.OPTIONS);
  if (supports(CAP.OPTIONS)) {
    try {
      const options = parseOptions(await checked(OP.GET_OPTIONS));
      if (options) {
        $('opt-battery').checked = (options.value & 1) !== 0;
        $('opt-debug').checked = (options.value & 2) !== 0;
      }
    } catch (e) { log(`options: ${e.message}`); }
  }
  renderUnlock(); renderProfiles(); renderStatus();
  clearInterval(state.telemetryTimer);
  const poll = async () => {
    if (!state.device || state.flashing) return;
    try {
      const tel = parseTelemetry(await checked(OP.TELEMETRY));
      if (tel?.percent != null) {
        state.battery = tel.percent;
        $('cc-battery').textContent = `${tel.percent}%${tel.charging ? ` · ${t('charging')}` : ''}`;
        renderStatus();
      }
    } catch { /* best effort */ }
  };
  if (supports(CAP.TELEMETRY)) { poll(); state.telemetryTimer = setInterval(poll, 3000); }
}

async function connect() {
  try {
    const device = await pickDevice(CONFIG_FILTERS);
    if (!device) { log('no device picked', 'warn'); return; }
    state.device = device;
    state.unlockStatus = 'unknown'; state.unlockProduct = ''; state.awaitingUnlockCheck = false;
    log(`connected: ${device.productName || '(unnamed)'} ` +
      `${device.vendorId.toString(16).padStart(4, '0')}:${device.productId.toString(16).padStart(4, '0')}`, 'ok');
    await refreshCard();
    showTab('overview');
    toast(t('connectedToast'));
    await loadRecord().catch(e => log(`tuning load: ${e.message}`));
  } catch (e) { log(`connect failed: ${e.message}`); }
}
function disconnect() {
  state.device?.close().catch(() => {});
  state.device = null; state.info = null; state.battery = null;
  clearInterval(state.telemetryTimer);
  renderStatus(); renderProfiles();
  showTab(null);
}
$('connect-btn').onclick = connect;
$('cc-disconnect').onclick = disconnect;
$('cc-reconnect').onclick = async () => { disconnect(); await connect(); };
$('connect-sdp-btn').onclick = () => {
  state.flashStage = 'sdp';
  showTab('flash');
  refreshFlash();
};
navigator.hid?.addEventListener('disconnect', e => {
  if (e.device === state.device) {
    log('controller disconnected', 'warn');
    state.device = null; state.battery = null;
    clearInterval(state.telemetryTimer);
    renderStatus();
    if (!state.flashing) showTab(null);
  }
});

// ------------------------------------------------------------------ unlock check
function renderUnlock() {
  const status = state.unlockStatus;
  const btn = $('check-unlock-btn');
  btn.textContent = state.device && !state.awaitingUnlockCheck ? t('unlockCheckReboot') : t('unlockCheckPick');
  btn.disabled = state.flashing;
  const known = status !== 'unknown' || !!state.unlockProduct;
  const message = status === 'unlocked' ? t('unlockResultUnlocked')
    : status === 'locked' ? t('unlockResultLocked') : t('unlockResultUnknown');
  const detected = state.unlockProduct
    ? `<p>${t('unlockDetected')}: <b>${escapeHtml(state.unlockProduct)}</b> <span class="mono">(1fc9:0135)</span></p>` : '';
  const links = status === 'unlocked' ? '' :
    `<div class="row"><a class="btn tonal" href="${APP_URL}" target="_blank" rel="noopener">${t('unlockApp')}</a>` +
    `<a class="btn text" href="${UNLOCK_GUIDE_URL}" target="_blank" rel="noopener">${t('unlockGuide')}</a></div>`;
  for (const id of ['unlock-result', 'flash-unlock-result']) {
    const el = $(id);
    el.hidden = !known;
    el.className = `unlock-result ${status === 'unlocked' ? 'ok' : 'warn'}`;
    el.innerHTML = known ? `<strong>${escapeHtml(message)}</strong>${detected}${links}` : '';
  }
}
function setUnlockStatus(productName) {
  state.unlockStatus = sdpUnlockState(productName);
  state.unlockProduct = productName || '';
  state.awaitingUnlockCheck = false;
  renderUnlock(); renderStatus();
  log(`bootloader status: ${state.unlockStatus} (${state.unlockProduct || 'unnamed SDP device'})`,
    state.unlockStatus === 'unlocked' ? 'ok' : 'warn');
  return state.unlockStatus;
}
async function rebootToSdp() {
  try {
    const r = await command(OP.SDP);
    log(`SDP status ${statusName(r.status)}`);
  } catch {
    log('SDP sent, no reply (expected — device resets first)', 'warn');
  }
  state.device = null; state.battery = null;
  clearInterval(state.telemetryTimer);
  renderStatus();
}
$('check-unlock-btn').onclick = async () => {
  try {
    if (state.device && !state.awaitingUnlockCheck) {
      await rebootToSdp();
      state.awaitingUnlockCheck = true;
      renderUnlock(); renderStatus();
      log(t('unlockCheckingPick'), 'warn');
      return;
    }
    const device = await pickDevice([SDP_ID]);
    if (!device) { log('no flashing-mode device picked', 'warn'); return; }
    try { setUnlockStatus(device.productName); }
    finally { await device.close().catch(() => {}); }
  } catch (e) { log(`unlock check failed: ${e.message}`); }
};

// ------------------------------------------------------------------ profiles
function renderProfiles() {
  const list = $('profile-list');
  list.innerHTML = '';
  PROFILES.forEach((name, i) => {
    const active = state.info?.profile === i;
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'profile-row' + (active ? ' active' : '');
    row.disabled = !state.device || active;
    row.innerHTML =
      `<span class="profile-text"><strong>${name}</strong><small>${escapeHtml(t('profileDetails')[i])}</small></span>` +
      (active
        ? `<span class="profile-status"><span class="dot"></span>${t('profileActive')}</span>`
        : `<span class="profile-pick">${t('profilePick')}${icon('chevron')}</span>`);
    row.onclick = async () => {
      try {
        const r = await command(OP.SET_PROFILE, new Uint8Array([i]));
        if (r.status !== 0) throw new Error(statusName(r.status));
        log(`profile -> ${name}; reconnect the controller`, 'ok');
        disconnect();
      } catch (e) { log(`set profile: ${e.message}`); }
    };
    list.append(row);
  });
}
$('factory-reset').onclick = async () => {
  if (!await confirmDialog(t('resetConfirmTitle'), t('resetConfirmBody'), t('resetConfirm'))) return;
  try {
    const r = await command(OP.RESET);
    log(`reset status ${statusName(r.status)}`, 'ok');
    await refreshCard();
  } catch (e) { log(`reset: ${e.message}`); }
};

// ------------------------------------------------------------------ dropdowns
function createDropdown(root, options, value, onChange) {
  const btn = root.querySelector('.dropdown-btn');
  const menu = root.querySelector('.dropdown-menu');
  const valueEl = root.querySelector('.dropdown-value');
  let current = value, opts = options;
  function render() {
    valueEl.textContent = opts[current] ?? '';
    menu.innerHTML = '';
    opts.forEach((label, i) => {
      const li = document.createElement('li');
      li.setAttribute('role', 'option');
      li.setAttribute('aria-selected', String(i === current));
      li.innerHTML = `<span>${escapeHtml(label)}</span>${i === current ? icon('check') : ''}`;
      li.onclick = () => { current = i; menu.hidden = true; btn.setAttribute('aria-expanded', 'false'); render(); onChange(i); };
      menu.append(li);
    });
  }
  btn.onclick = e => {
    e.stopPropagation();
    const open = menu.hidden;
    document.querySelectorAll('.dropdown-menu').forEach(m => { m.hidden = true; });
    menu.hidden = !open;
    btn.setAttribute('aria-expanded', String(open));
  };
  render();
  return {
    setValue(v) { current = v; render(); },
    setOptions(o, v) { opts = o; if (v != null) current = v; render(); },
    get value() { return current; },
  };
}
document.addEventListener('click', () =>
  document.querySelectorAll('.dropdown-menu').forEach(m => { m.hidden = true; }));
const profileDropdown = createDropdown($('tuning-profile-dd'), PROFILES, state.tuningProfile, i => {
  state.tuningProfile = i;
  if (state.device) loadRecord().catch(e => log(e.message));
});

// ------------------------------------------------------------------ tuning
const BUTTON_COUNT = 17;
const SLIDER_DEFS = {
  led:     { key: KEY.LED, label: 'led', max: 4, unit: '' },
  dzL:     { key: KEY.DEADZONE, label: 'dzLeft', max: 40, unit: '%' },
  dzR:     { key: KEY.RIGHT_DEADZONE, label: 'dzRight', max: 40, unit: '%' },
  dzOuter: { key: KEY.OUTER_DEADZONE, label: 'dzOuter', max: 30, unit: '%' },
  dzAnti:  { key: KEY.ANTI_DEADZONE, label: 'dzAnti', max: 40, unit: '%' },
  trigLow: { key: KEY.TRIGGER_LOW, label: 'trigLow', max: 99, unit: '%' },
  trigHigh:{ key: KEY.TRIGGER_HIGH, label: 'trigHigh', max: 100, unit: '%' },
  trigDig: { key: KEY.TRIGGER_DIGITAL, label: 'trigDigital', max: 100, unit: '%' },
  rumble:  { key: KEY.RUMBLE, label: 'rumble', max: 100, unit: '%' },
  idle:    { key: KEY.IDLE, label: 'idle', max: 60, unit: '' },
  idleLinked:{ key: KEY.IDLE_LINKED, label: 'idleLinked', max: 60, unit: '' },
  turboRate:{ key: KEY.TURBO_RATE, label: 'turboRate', max: 30, unit: '' },
};
function sliderRow(def) {
  const row = document.createElement('div');
  row.className = 'slider-row';
  const id = `slider-${def.key}`;
  row.innerHTML = `<label for="${id}">${t(def.label)}</label><output></output>`;
  const input = document.createElement('input');
  input.type = 'range'; input.id = id; input.min = 0; input.max = def.max;
  input.dataset.key = def.key; input.dataset.unit = def.unit;
  if (def.max <= 4) input.step = 1;
  input.oninput = () => {
    input.style.setProperty('--fill', `${input.value / def.max * 100}%`);
    state.record[def.key] = +input.value;
    row.querySelector('output').textContent = input.value + def.unit;
    onRecordEdited();
  };
  row.append(input);
  return row;
}
function connectedGroup(labelKey, key, optionKeys, extraClass = '') {
  const wrap = document.createElement('div');
  wrap.className = 'select-block ' + extraClass;
  wrap.innerHTML = `<span>${t(labelKey)}</span>`;
  const group = document.createElement('div');
  group.className = 'connected-group small';
  group.dataset.groupKey = key;
  optionKeys.forEach((optKey, i) => {
    const btn = document.createElement('button');
    btn.type = 'button'; btn.className = 'btn'; btn.textContent = t(optKey);
    btn.onclick = () => { state.record[key] = i; syncTuningControls(); onRecordEdited(); };
    group.append(btn);
  });
  wrap.append(group);
  return wrap;
}
function card(titleKey, children, headExtra) {
  const el = document.createElement('div');
  el.className = 'card';
  if (headExtra) {
    const head = document.createElement('div');
    head.className = 'card-head-row';
    head.innerHTML = `<h2>${t(titleKey)}</h2>`;
    head.append(headExtra);
    el.append(head);
  } else {
    el.innerHTML = `<h2>${t(titleKey)}</h2>`;
  }
  children.forEach(c => el.append(c));
  return el;
}
const pair = (a, b) => {
  const el = document.createElement('div');
  el.className = 'slider-pair';
  el.append(sliderRow(SLIDER_DEFS[a]), sliderRow(SLIDER_DEFS[b]));
  return el;
};
function curvePair() {
  const el = document.createElement('div');
  el.className = 'curve-pair';
  el.append(
    connectedGroup('curveLeft', KEY.CURVE, ['curveLinear', 'curveSoft', 'curveAggressive']),
    connectedGroup('curveRight', KEY.RIGHT_CURVE, ['curveLinear', 'curveSoft', 'curveAggressive']));
  return el;
}
function buildTuningControls() {
  const host = $('tuning-cards');
  host.innerHTML = '';

  const flags = document.createElement('div');
  flags.className = 'check-grid';
  [['invertLX',1],['invertLY',2],['invertRX',4],['invertRY',8],['swapSticks',16]].forEach(([label, bit]) => {
    const wrap = document.createElement('label');
    wrap.className = 'check-chip';
    const input = document.createElement('input');
    input.type = 'checkbox'; input.dataset.flag = bit;
    input.onchange = () => {
      state.record[KEY.STICK_FLAGS] = input.checked
        ? state.record[KEY.STICK_FLAGS] | bit : state.record[KEY.STICK_FLAGS] & ~bit;
      onRecordEdited();
    };
    wrap.append(input, document.createTextNode(t(label)));
    flags.append(wrap);
  });
  const flagsBlock = document.createElement('div');
  flagsBlock.className = 'select-block';
  flagsBlock.innerHTML = `<span>${t('stickFlags')}</span>`;
  flagsBlock.append(flags);

  host.append(card('cardSticks', [
    pair('dzL', 'dzR'), pair('dzOuter', 'dzAnti'),
    connectedGroup('dzShape', KEY.DEADZONE_SHAPE, ['shapeRadial', 'shapeAxial'], 'shape-block'),
    curvePair(),
    flagsBlock,
  ]));
  host.append(card('cardTriggers', [
    pair('trigLow', 'trigHigh'), sliderRow(SLIDER_DEFS.trigDig),
  ]));
  const rumbleTestBtn = document.createElement('button');
  rumbleTestBtn.type = 'button'; rumbleTestBtn.className = 'btn tonal';
  rumbleTestBtn.textContent = t('rumbleTest');
  rumbleTestBtn.onclick = async () => {
    try {
      const level = Math.round(state.record[KEY.RUMBLE] * 2.55);
      const r = await command(OP.TEST_RUMBLE, new Uint8Array([level]));
      log(`rumble status ${statusName(r.status)}`);
    } catch (e) { log(`rumble: ${e.message}`); }
  };
  host.append(card('cardResponse', [
    sliderRow(SLIDER_DEFS.led), sliderRow(SLIDER_DEFS.rumble), pair('idle', 'idleLinked'),
  ], rumbleTestBtn));

  const turbo = document.createElement('div');
  turbo.className = 'check-grid';
  for (let i = 0; i < BUTTON_COUNT; i++) {
    const wrap = document.createElement('label');
    wrap.className = 'check-chip';
    const input = document.createElement('input');
    input.type = 'checkbox'; input.dataset.turbo = i;
    input.onchange = () => {
      const byte = KEY.TURBO + (i >> 3), bit = 1 << (i & 7);
      state.record[byte] = input.checked ? state.record[byte] | bit : state.record[byte] & ~bit;
      onRecordEdited();
    };
    wrap.append(input, document.createTextNode(t('btnNames')[i]));
    turbo.append(wrap);
  }
  const turboBlock = document.createElement('div');
  turboBlock.className = 'select-block';
  turboBlock.innerHTML = `<span>${t('turboButtons')}</span>`;
  turboBlock.append(turbo);

  const remap = document.createElement('div');
  remap.className = 'remap-grid';
  for (let i = 0; i < BUTTON_COUNT; i++) {
    const item = document.createElement('div');
    item.className = 'remap-item';
    item.innerHTML = `<span>${escapeHtml(t('btnNames')[i])}</span>
      <div class="dropdown"><button class="dropdown-btn" type="button" aria-haspopup="listbox" aria-expanded="false">
      <span class="dropdown-value"></span><span class="dropdown-chevron">${icon('chevron-down')}</span></button>
      <ul class="dropdown-menu" role="listbox" hidden></ul></div>`;
    const dd = createDropdown(item.querySelector('.dropdown'), t('btnNames'),
      state.record[KEY.REMAP + i], v => { state.record[KEY.REMAP + i] = v; onRecordEdited(); });
    item.dataset.remapIndex = i;
    item._dropdown = dd;
    remap.append(item);
  }
  const remapBlock = document.createElement('div');
  remapBlock.className = 'select-block';
  remapBlock.innerHTML = `<span>${t('remap')}</span>`;
  remapBlock.append(remap);

  host.append(card('cardTurboRemap', [sliderRow(SLIDER_DEFS.turboRate), turboBlock, remapBlock]));
}
function syncTuningControls() {
  document.querySelectorAll('#tuning-cards input[type=range]').forEach(input => {
    input.value = state.record[+input.dataset.key];
    input.style.setProperty('--fill', `${input.value / input.max * 100}%`);
    input.closest('.slider-row').querySelector('output').textContent = input.value + input.dataset.unit;
  });
  document.querySelectorAll('[data-group-key]').forEach(group => {
    const key = +group.dataset.groupKey;
    [...group.children].forEach((btn, i) =>
      btn.setAttribute('aria-pressed', String(state.record[key] === i)));
  });
  document.querySelectorAll('[data-flag]').forEach(input => {
    input.checked = (state.record[KEY.STICK_FLAGS] & +input.dataset.flag) !== 0;
  });
  document.querySelectorAll('[data-turbo]').forEach(input => {
    const i = +input.dataset.turbo;
    input.checked = (state.record[KEY.TURBO + (i >> 3)] & (1 << (i & 7))) !== 0;
  });
  document.querySelectorAll('[data-remap-index]').forEach(item => {
    item._dropdown.setValue(state.record[KEY.REMAP + +item.dataset.remapIndex]);
  });
  drawPreview();
  updateSaveBar();
}
function onRecordEdited() { drawPreview(); updateSaveBar(); }
function updateSaveBar() {
  const dirty = state.record.some((v, i) => v !== state.savedRecord[i]);
  $('save-bar').hidden = !dirty || state.tab !== 'tuning';
}

// preview: stick circles, response curve, trigger range
function curveValue(curve, x) {
  if (curve === 1) return x * x * (3 - 2 * x) * 0.7 + x * 0.3;      // soft
  if (curve === 2) return Math.min(1, x * 1.35) ** 0.75;              // aggressive
  return x;                                                            // linear
}
function drawStickPreview(svg, dz, curve) {
  const r = state.record;
  const outer = 54, cx = 60, cy = 60;
  const dzR = outer * dz / 50, outerR = outer * (1 - r[KEY.OUTER_DEADZONE] / 100);
  const antiR = outer * r[KEY.ANTI_DEADZONE] / 100;
  const axial = r[KEY.DEADZONE_SHAPE] === 1;
  const dzShape = axial
    ? `<rect x="${cx - dzR}" y="${cy - dzR}" width="${dzR * 2}" height="${dzR * 2}" rx="4"/>`
    : `<circle cx="${cx}" cy="${cy}" r="${dzR}"/>`;
  svg.innerHTML = `
    <circle cx="${cx}" cy="${cy}" r="${outer}" fill="var(--surface-container)"/>
    <circle cx="${cx}" cy="${cy}" r="${outerR}" fill="none" stroke="var(--outline-variant)" stroke-width="1.5"/>
    <g fill="var(--error-container)" stroke="var(--error)" stroke-width="1">${dzShape}</g>
    ${antiR > 1 ? `<circle cx="${cx}" cy="${cy}" r="${antiR}" fill="none" stroke="var(--warning)" stroke-width="1.5" stroke-dasharray="3 3"/>` : ''}
    <path d="M${cx - outer} ${cy}H${cx + outer}M${cx} ${cy - outer}V${cy + outer}" stroke="var(--outline-variant)" stroke-width="1"/>
    <circle cx="${cx}" cy="${cy}" r="4" fill="var(--primary)"/>`;
}
function drawPreview() {
  const r = state.record;
  drawStickPreview($('preview-l'), r[KEY.DEADZONE], r[KEY.CURVE]);
  drawStickPreview($('preview-r'), r[KEY.RIGHT_DEADZONE], r[KEY.RIGHT_CURVE]);
  const W = 260, H = 150, pad = 14;
  const path = curve => {
    let d = '';
    for (let i = 0; i <= 24; i++) {
      const x = i / 24, y = curveValue(curve, x);
      d += `${i ? 'L' : 'M'}${(pad + x * (W - pad * 2)).toFixed(1)} ${(H - pad - y * (H - pad * 2)).toFixed(1)}`;
    }
    return d;
  };
  $('preview-curve').innerHTML = `
    <path d="M${pad} ${pad}V${H - pad}H${W - pad}" fill="none" stroke="var(--outline-variant)"/>
    <path d="M${pad} ${H - pad}L${W - pad} ${pad}" fill="none" stroke="var(--outline-variant)" stroke-dasharray="3 4"/>
    <path d="${path(r[KEY.RIGHT_CURVE])}" fill="none" stroke="var(--on-surface-variant)" stroke-width="2"/>
    <path d="${path(r[KEY.CURVE])}" fill="none" stroke="var(--primary)" stroke-width="2.5"/>`;
  const range = document.querySelector('#preview-trigger .trigger-range');
  range.style.left = `${r[KEY.TRIGGER_LOW]}%`;
  range.style.width = `${Math.max(0, r[KEY.TRIGGER_HIGH] - r[KEY.TRIGGER_LOW])}%`;
  document.querySelector('#preview-trigger .trigger-digital').style.left = `${r[KEY.TRIGGER_DIGITAL]}%`;
  $('preview-trigger-label').textContent =
    `${r[KEY.TRIGGER_LOW]}% – ${r[KEY.TRIGGER_HIGH]}% · ${r[KEY.TRIGGER_DIGITAL]}%`;
}

async function loadRecord() {
  const profile = state.tuningProfile;
  if (!supports(CAP.RECORD)) throw new Error('firmware does not expose profile records (CAP_RECORD)');
  const parsed = parseRecord(await checked(OP.GET_PROFILE_RECORD, new Uint8Array([profile])));
  if (!parsed) throw new Error('invalid record reply');
  state.record = parsed.record;
  state.savedRecord = new Uint8Array(parsed.record);
  syncTuningControls();
  log(`tuning loaded for ${PROFILES[profile]}`, 'ok');
}
$('tuning-load').onclick = () => loadRecord().catch(e => log(`tuning load: ${e.message}`));
$('tuning-defaults').onclick = () => {
  state.record = new Uint8Array(DEFAULT_RECORD);
  syncTuningControls(); onRecordEdited();
};
$('tuning-revert').onclick = () => {
  state.record = new Uint8Array(state.savedRecord);
  syncTuningControls();
};
$('tuning-apply').onclick = async () => {
  try {
    if (!recordValid(state.record)) throw new Error('record is out of range (check trigger low < high)');
    const parsed = parseRecord(await checked(
      OP.SET_PROFILE_RECORD, recordWrite(state.tuningProfile, 0, state.record)));
    if (!parsed) throw new Error('invalid record reply');
    state.record = parsed.record;
    state.savedRecord = new Uint8Array(parsed.record);
    syncTuningControls();
    log(`tuning applied to ${PROFILES[state.tuningProfile]}`, 'ok');
    toast(t('appliedToast'));
  } catch (e) { log(`tuning apply: ${e.message}`); }
};
$('tuning-save').onclick = async () => {
  try {
    await $('tuning-apply').onclick();
    const r = await command(OP.SAVE, new Uint8Array(0), { taggedSave: true });
    log(`save status ${statusName(r.status)}`, 'ok');
    toast(t('savedToast'));
  } catch (e) { log(`save: ${e.message}`); }
};
$('tuning-export').onclick = () => { $('tuning-share').value = exportRecord(state.record); };
$('tuning-import').onclick = () => {
  const record = importRecord($('tuning-share').value);
  if (!record) { log('import: invalid share code'); return; }
  state.record = record;
  syncTuningControls(); onRecordEdited();
  log('tuning imported (not applied yet)', 'warn');
};
const calibrate = step => async () => {
  try {
    const payload = await checked(OP.CALIBRATE, new Uint8Array([step]));
    log(`calibrate step ${step} -> ${payload[0] ?? 0}`);
  } catch (e) { log(`calibrate: ${e.message}`); }
};
$('calibrate-btn').onclick = calibrate(0);
$('range-start').onclick = calibrate(1);
$('range-finish').onclick = calibrate(2);
$('range-cancel').onclick = calibrate(3);
for (const [id, bit] of [['opt-battery', 1], ['opt-debug', 2]]) {
  $(id).onchange = async e => {
    try {
      await checked(OP.SET_OPTIONS, new Uint8Array([bit, e.target.checked ? bit : 0]));
      log(`option ${bit} -> ${e.target.checked}`);
    } catch (err) { log(`options: ${err.message}`); e.target.checked = !e.target.checked; }
  };
}

// ------------------------------------------------------------------ input test
const GRID_BUTTONS = [
  ['A',0],['B',1],['X',2],['Y',3],['LB',4],['RB',5],
  ['L3',10],['R3',11],['Start',9],['Back',8],['Guide',16],['Capture',17],
  ['up',12],['down',13],['left',14],['right',15],['Assistant',18],null,
];
const SVG_BUTTONS = {
  0:'btn-a',1:'btn-b',2:'btn-x',3:'btn-y',4:'btn-lb',5:'btn-rb',
  8:'btn-back',9:'btn-start',12:'btn-up',13:'btn-down',14:'btn-left',15:'btn-right',
  16:'btn-guide',17:'btn-capture',18:'btn-assistant',
};
function renderButtonsGrid() {
  const grid = $('buttons-grid');
  grid.innerHTML = '';
  const names = { up: '↑', down: '↓', left: '←', right: '→' };
  GRID_BUTTONS.forEach(entry => {
    const el = document.createElement('span');
    el.className = 'pad-btn';
    if (entry) { el.textContent = names[entry[0]] || entry[0]; el.dataset.padIndex = entry[1]; } else el.classList.add('empty');
    grid.append(el);
  });
}
let gamepadRaf = null;
function startGamepadLoop() {
  stopGamepadLoop();
  const fmt = v => `${v >= 0 ? '+' : '−'}${Math.abs(v).toFixed(2)}`;
  const tick = () => {
    const pad = [...navigator.getGamepads()].find(Boolean);
    $('gamepad-name').textContent = pad
      ? pad.id.replace(/\s*\(Vendor:.*\)$/, '') +
        (pad.id.match(/Vendor: ([0-9a-f]+) Product: ([0-9a-f]+)/i)
          ? ` · ${RegExp.$1}:${RegExp.$2}` : '')
      : t('testHint');
    const axes = pad ? pad.axes : [0, 0, 0, 0];
    const [lx, ly, rx, ry] = axes;
    const setRadar = (id, coordsId, x, y) => {
      const dot = document.querySelector(`#${id} .radar-dot`);
      dot.style.left = `${50 + x * 42}%`;
      dot.style.top = `${50 + y * 42}%`;
      $(coordsId).textContent = `X ${fmt(x)} · Y ${fmt(y)}`;
    };
    setRadar('radar-l', 'coords-l', lx, ly);
    setRadar('radar-r', 'coords-r', rx, ry);
    const lt = pad?.buttons[6]?.value || 0, rt = pad?.buttons[7]?.value || 0;
    $('bar-lt').style.width = `${lt * 100}%`;
    $('bar-rt').style.width = `${rt * 100}%`;
    $('pct-lt').textContent = `${Math.round(lt * 100)}%`;
    $('pct-rt').textContent = `${Math.round(rt * 100)}%`;
    document.querySelectorAll('#buttons-grid .pad-btn[data-pad-index]').forEach(el => {
      el.classList.toggle('on', !!pad?.buttons[+el.dataset.padIndex]?.pressed);
    });
    const dirNames = { up: '↑', down: '↓', left: '←', right: '→' };
    const pressedNames = GRID_BUTTONS.filter(Boolean)
      .filter(([, i]) => pad?.buttons[i]?.pressed).map(([name]) => dirNames[name] || name);
    if (lt > 0.05) pressedNames.push('LT');
    if (rt > 0.05) pressedNames.push('RT');
    const stateKey = pressedNames.join('|') + lang;
    if (stateKey !== tick._stateKey) {
      tick._stateKey = stateKey;
      $('active-presses').innerHTML = pressedNames.length
        ? pressedNames.map(n => `<span class="press-chip">${escapeHtml(n)}</span>`).join('')
        : `<span class="muted small">${t('testNoPresses')}</span>`;
    }
    $('test-summary').textContent = pad
      ? `L ${fmt(lx)}, ${fmt(ly)} · R ${fmt(rx)}, ${fmt(ry)} · LT ${Math.round(lt * 100)}% · RT ${Math.round(rt * 100)}%`
      : '';
    for (const [index, id] of Object.entries(SVG_BUTTONS)) {
      document.getElementById(id)?.classList.toggle('pressed', !!pad?.buttons[index]?.pressed);
    }
    const stickL = document.getElementById('stick-left');
    const stickR = document.getElementById('stick-right');
    stickL?.setAttribute('transform', `translate(${lx * 10} ${ly * 10})`);
    stickR?.setAttribute('transform', `translate(${rx * 10} ${ry * 10})`);
    stickL?.classList.toggle('pressed', !!pad?.buttons[10]?.pressed);
    stickR?.classList.toggle('pressed', !!pad?.buttons[11]?.pressed);
    const ltFill = document.getElementById('lt-fill');
    const rtFill = document.getElementById('rt-fill');
    if (ltFill) ltFill.setAttribute('width', String(lt * 52));
    if (rtFill) rtFill.setAttribute('width', String(rt * 52));
    gamepadRaf = requestAnimationFrame(tick);
  };
  tick();
}
function stopGamepadLoop() {
  if (gamepadRaf) cancelAnimationFrame(gamepadRaf);
  gamepadRaf = null;
}

// ------------------------------------------------------------------ flashing
const FLASHLOADER_FILES = [
  ['flashloader', 'restricted_ivt_flashloader.bin'],
  ['fcbVendor', 'flashloader_fcb_get_vendor_id.bin'],
  ['fcbW25q', 'flashloader_fcb_w25q128jw.bin'],
];
function renderChecklist() {
  const list = $('file-checklist');
  list.innerHTML = '';
  for (const [key, name] of FLASHLOADER_FILES) {
    const data = state.files[key];
    const li = document.createElement('li');
    li.className = data ? 'loaded' : '';
    li.tabIndex = 0;
    li.innerHTML = `<span class="ficon">${icon('file')}</span>
      <span class="fname">${name}</span>
      <span class="fstatus">${data ? fmtSize(data.length) : t('fileMissing')}</span>
      <span class="fcheck">${data ? icon('check') : ''}</span>`;
    const pick = () => pickFlashloaderFile(key);
    li.onclick = pick;
    li.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick(); } };
    list.append(li);
  }
  const allLoaded = FLASHLOADER_FILES.every(([key]) => state.files[key]);
  if (allLoaded && !state.flashloaderExpanded) {
    $('flashloader-drop').hidden = true;
    $('flashloader-summary').hidden = false;
  } else {
    $('flashloader-drop').hidden = false;
    $('flashloader-summary').hidden = true;
  }
}
function pickFlashloaderFile(key) {
  const input = document.createElement('input');
  input.type = 'file'; input.accept = '.bin'; input.hidden = true;
  document.body.append(input);
  input.onchange = async () => {
    const file = input.files?.[0];
    if (file) await acceptFlashloaderFiles([file], key);
    input.remove();
  };
  input.click();
}
async function acceptFlashloaderFiles(files, forceKey = null) {
  for (const file of files) {
    const bytes = new Uint8Array(await file.arrayBuffer());
    let key = forceKey;
    if (!key) {
      const match = FLASHLOADER_FILES.find(([, name]) => name === file.name);
      if (!match) { log(`ignored unknown file: ${file.name}`, 'warn'); continue; }
      key = match[0];
    }
    state.files[key] = bytes;
    log(`${file.name}: ${bytes.length} bytes`, 'ok');
  }
  if (FLASHLOADER_FILES.every(([key]) => state.files[key])) state.flashloaderExpanded = false;
  renderChecklist(); refreshFlash();
}
function setupDropzone(el, onFiles) {
  el.onclick = () => onFiles(null);
  el.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onFiles(null); } };
  el.ondragover = e => { e.preventDefault(); el.classList.add('drag'); };
  el.ondragleave = () => el.classList.remove('drag');
  el.ondrop = e => {
    e.preventDefault(); el.classList.remove('drag');
    onFiles([...e.dataTransfer.files]);
  };
}
setupDropzone($('image-drop'), files => {
  if (files?.length) acceptImage(files[0]);
  else $('flash-file').click();
});
$('flash-file').onchange = e => {
  if (e.target.files?.[0]) acceptImage(e.target.files[0]);
  e.target.value = '';
};
setupDropzone($('flashloader-drop'), files => {
  if (files?.length) acceptFlashloaderFiles(files);
  else $('flashloader-multi').click();
});
$('flashloader-multi').onchange = e => {
  acceptFlashloaderFiles([...e.target.files]);
  e.target.value = '';
};
$('flashloader-edit').onclick = () => {
  state.flashloaderExpanded = true;
  renderChecklist();
};
async function acceptImage(file) {
  state.image = null; state.imageBytes = null;
  try {
    const bytes = new Uint8Array(await file.arrayBuffer());
    const image = await validateImage(bytes, file.name);
    state.image = image; state.imageBytes = bytes;
    log(`image ok: ${image.filename} -> ${image.partition}${image.official ? ' (official)' : ''}`, 'ok');
  } catch (err) {
    log(`image rejected: ${err.message}`);
    state.imageError = err.message;
  }
  renderImageCard(); refreshFlash();
}
function renderImageCard() {
  const el = $('flash-report');
  const image = state.image;
  $('image-drop').hidden = !!image;
  if (!image && !state.imageError) { el.hidden = true; return; }
  el.hidden = false;
  if (!image) {
    el.className = 'image-card error';
    el.innerHTML = `<span>${escapeHtml(state.imageError)}</span>`;
    return;
  }
  el.className = 'image-card';
  const build = image.build
    ? `<span class="mono">Build ${image.build.version} · ${image.build.commit} · ${image.build.built}</span>` : '';
  el.innerHTML = `
    <div class="row"><strong>${escapeHtml(image.known || t('customImage'))}</strong>
      <button class="btn text" type="button" id="image-replace">${t('replace')}</button></div>
    <span class="mono image-meta" title="${escapeHtml(image.filename)} · ${fmtSize(image.size)}">${escapeHtml(image.filename)} · ${fmtMB(image.size)} · ${t('slot')} ${image.partition.replace('Application ', '')} (0x${image.offset.toString(16)})</span>
    ${build}
    <div class="sha-row"><span class="mono sha-value" title="${image.sha256}">SHA-256: ${image.sha256}</span>
      <button class="icon-btn sha-copy" type="button" id="image-copy-sha" title="${t('copySha')}" aria-label="${t('copySha')}">${icon('copy')}</button></div>`;
  $('image-replace').onclick = () => $('flash-file').click();
  $('image-copy-sha').onclick = async () => {
    await navigator.clipboard?.writeText(image.sha256);
    toast(t('shaCopied'));
  };
}
function flashMissing() {
  const missing = [];
  if (!state.image) missing.push(t('missingImage'));
  if (!FLASHLOADER_FILES.every(([key]) => state.files[key])) missing.push(t('missingFlashloader'));
  if (!$('flash-risk').checked) missing.push(t('missingRisk'));
  return missing;
}
const flashReady = () => flashMissing().length === 0 && !state.flashing;
function refreshFlash() {
  renderUnlock();
  const missing = flashMissing();
  $('flash-missing').textContent = missing.length
    ? `${t('flashMissingPrefix')} ${missing.join(', ')}` : t('flashReady');
  const ready = flashReady();
  $('stage-update-btn').disabled = !(ready && state.device);
  $('stage-sdp-btn').disabled = !ready;
  $('stage-flashloader-btn').disabled = !ready;
  const order = ['update', 'sdp', 'flashloader', 'write'];
  document.querySelectorAll('#flash-stages li').forEach(li => {
    const i = order.indexOf(li.dataset.stage), cur = order.indexOf(state.flashStage);
    li.classList.toggle('current', i === cur && state.flashStage !== 'done');
    li.classList.toggle('done', i < cur || state.flashStage === 'done');
    li.classList.toggle('error', state.flashError && i === cur);
    const marker = li.querySelector('.stage-marker');
    marker.innerHTML = (i < cur || state.flashStage === 'done')
      ? icon('check') : `<span class="stage-num">${i + 1}</span>`;
  });
}
$('flash-risk').onchange = refreshFlash;

async function beginFlash() {
  state.flashing = true; state.flashError = false;
  try { state.wakeLock = await navigator.wakeLock?.request('screen'); } catch {}
  window.addEventListener('beforeunload', warnUnload);
  refreshFlash();
}
function endFlash() {
  state.flashing = false;
  state.wakeLock?.release().catch(() => {});
  state.wakeLock = null;
  window.removeEventListener('beforeunload', warnUnload);
  refreshFlash();
}
function warnUnload(e) { e.preventDefault(); e.returnValue = ''; }
function setFlashStatus(text) { $('flash-status').textContent = text; }
function flashProgress(p) {
  const bar = $('flash-progress-bar');
  switch (p.stage) {
    case 'target':
      setFlashStatus(`${p.partition} · 0x${p.offset.toString(16)} · ${fmtSize(p.bytes)}`);
      break;
    case 'detecting-mcu': case 'detecting-flash':
      $('flash-phase').textContent = t('phaseDetecting'); break;
    case 'writing-bootloader':
      $('flash-phase').textContent = t('phaseBootloader'); break;
    case 'erasing': case 'writing': {
      const pct = Math.round(p.done / p.total * 100);
      bar.style.width = `${pct}%`;
      $('flash-percent').textContent = `${pct}%`;
      $('flash-phase').textContent = t(p.stage === 'erasing' ? 'phaseErasing' : 'phaseWriting');
      $('flash-bytes').textContent = `${fmtBytes(p.done)} / ${fmtSize(p.total)}`;
      break;
    }
    case 'restarting':
      $('flash-phase').textContent = t('phaseRestarting'); break;
  }
}
$('stage-update-btn').onclick = async () => {
  if (!flashReady() || !state.device) return;
  await beginFlash();
  try {
    state.flashStage = 'update'; refreshFlash();
    await rebootToSdp();
    state.flashStage = 'sdp';
    setFlashStatus(t('unlockCheckingPick'));
  } catch (e) {
    state.flashError = true;
    log(`flashing mode: ${e.message}`); setFlashStatus(e.message); endFlash();
  }
  refreshFlash();
};
$('stage-sdp-btn').onclick = async () => {
  if (!flashReady()) return;
  if (!state.flashing) await beginFlash();
  let transport = null;
  try {
    state.flashStage = 'sdp'; refreshFlash();
    const device = await pickDevice([SDP_ID]);
    if (!device) { log('no flashing-mode device picked', 'warn'); return; }
    const unlockStatus = setUnlockStatus(device.productName);
    log(`flashing mode: ${device.productName || '(unnamed)'} — ${unlockStatus}`);
    if (unlockStatus !== 'unlocked' && !state.image.official) {
      throw new Error(t('unlockResultLocked'));
    }
    transport = new WebHidTransport(device);
    setFlashStatus(lang === 'ru' ? 'Загружаю flashloader…' : 'Loading the flashloader…');
    await loadFlashloader(transport, state.files.flashloader);
    log('flashloader loaded, controller re-enumerates as 15a2:0073', 'ok');
    state.flashStage = 'flashloader';
    setFlashStatus(lang === 'ru'
      ? 'Flashloader запущен. Теперь выберите его в окне браузера.'
      : 'Flashloader is running. Now pick it in the chooser.');
  } catch (e) {
    state.flashError = true;
    log(`flashloader load failed: ${e.message}`); setFlashStatus(e.message); endFlash();
  } finally {
    transport?.close(); refreshFlash();
  }
};
$('stage-flashloader-btn').onclick = async () => {
  if (!flashReady()) return;
  if (!state.flashing) await beginFlash();
  let transport = null;
  try {
    state.flashStage = 'flashloader'; refreshFlash();
    const device = await pickDevice([FLASHLOADER_ID]);
    if (!device) { log('no flashloader device picked', 'warn'); return; }
    transport = new WebHidTransport(device);
    state.flashStage = 'write'; refreshFlash();
    const flasher = new Flashloader(transport, state.files.fcbVendor, state.files.fcbW25q);
    await flasher.flash(state.imageBytes, flashProgress);
    state.flashStage = 'done';
    $('flash-progress-bar').style.width = '100%';
    $('flash-percent').textContent = '100%';
    setFlashStatus(t('flashDone'));
    log('flash complete', 'ok');
    toast(t('flashDone'));
  } catch (e) {
    state.flashError = true;
    log(`flash failed: ${e.message}`); setFlashStatus(e.message);
  } finally {
    transport?.close(); endFlash();
  }
};

// ------------------------------------------------------------------ init
$('mobile-block').hidden = !isMobile;
$('unsupported').hidden = isMobile || supported;
$('app').hidden = isMobile || !supported;
buildTuningControls();
applyLang();
syncTuningControls();
showTab(null);
refreshFlash();
if (supported) log('WebHID ready. Connect the controller over USB.', 'ok');
else if (!isMobile) log('WebHID is not available in this browser', 'warn');
