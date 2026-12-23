Stadia+ for Linux
==================

Files in this archive:
  stadia-hid-config          GUI app (settings, input tester, unlock, flashing)
  stadia-hid-config-cli      Command-line tool
  70-stadia-controller.rules udev rules for non-root HID access
  stadia-controller.desktop  Optional desktop launcher
  stadia-controller.svg      Optional application icon

1. Install udev rules (once)

     sudo cp 70-stadia-controller.rules /etc/udev/rules.d/
     sudo udevadm control --reload-rules && sudo udevadm trigger

   Unplug and replug the controller afterwards. These rules are needed for
   normal configuration as well as unlocking and flashing, which open the
   update-mode devices (1fc9:0135 SDP, 15a2:0073 flashloader) via hidraw.

2. Runtime libraries

   Normally already present on desktop distributions:
   libudev, libdbus-1 (Bluetooth via BlueZ), fontconfig, libxkbcommon,
   and X11 or Wayland.

3. Run the app

     ./stadia-hid-config

   Optional launcher setup (place the binary on your PATH first):
     cp stadia-controller.desktop ~/.local/share/applications/
     cp stadia-controller.svg ~/.local/share/icons/hicolor/scalable/apps/

4. Settings and logs

   Stored under: ${XDG_DATA_HOME:-~/.local/share}/StadiaController/
