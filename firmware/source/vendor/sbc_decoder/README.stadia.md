# SBC decoder

This directory contains the Bluedroid / Open Interface SBC decoder sources distributed in BTstack. The source location, upstream commit, archive hash, and per-file hashes are recorded in `manifest.json`.

The firmware calls `OI_CODEC_SBC_DecoderReset` and `OI_CODEC_SBC_DecodeFrame` directly. Input parsing and frame bounds are handled by the firmware integration. The upstream source notices are retained with the files. Redistribution must include `LICENSE-2.0.txt` and the separate NXP notice for the codec and SAI bring-up code.
