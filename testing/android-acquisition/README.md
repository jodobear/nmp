# Android acquisition reproducer

Public NMP API only. `device` opens a live kind-24900 query against a caller-supplied
Android serial's reversed localhost relay. It first isolates direct redb and production
`RedbStore::open` against distinct runner-owned files, then opens the same query with an
explicit engine store. Output contains only closed owner/stage names.

Build host lab and Android device binaries from the pinned Upay Nix environment, then:

```text
ANDROID_SERIAL=emulator-5554 testing/android-acquisition/run-device.sh
```

The caller must run it under the guarded AVD wrapper. The runner refuses an existing
`tcp:7001` reverse, creates one sanitized per-run device directory, and removes only
that verified reverse and directory during teardown.
