# Stadia+ Python tools

A small Python library and CLI for talking to a Stadia+ controller, plus
a minimal tkinter GUI. This is the simplest way to script the
controller; for tuning and firmware installation use the
[desktop app](../desktop/README.md).

## Use

```sh
pip install hidapi
python stadia_gui.py
```

`stadia_hid.py` works both as a library and a CLI with the basic
operations: `info`, `get`, `set-profile`, `save`, `reset`, and reboot
into update mode (`sdp`). The GUI covers profile switching, save, reset
and refresh — no tuning.

English only.
