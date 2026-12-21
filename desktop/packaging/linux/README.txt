Stadia Controller for Linux
===========================

stadia-hid-config      graphical app (settings, input tester, firmware install)
stadia-hid-config-cli  command-line tool

1. Allow your user to open the controller (once):

     sudo cp 70-stadia-controller.rules /etc/udev/rules.d/
     sudo udevadm control --reload-rules && sudo udevadm trigger

   Replug the controller afterwards. Firmware installation also needs these
   rules: the update-mode devices (1fc9:0135, 15a2:0073) are opened as hidraw.

2. Runtime libraries (usually present on a desktop install):
   libudev, libdbus-1 (Bluetooth via BlueZ), fontconfig, libxkbcommon,
   and X11 or Wayland.

3. Run ./stadia-hid-config
   Optional: copy stadia-controller.desktop to ~/.local/share/applications/
   and stadia-controller.svg to ~/.local/share/icons/hicolor/scalable/apps/
   (put the binary on your PATH first).

Settings and logs: ${XDG_DATA_HOME:-~/.local/share}/StadiaController/
