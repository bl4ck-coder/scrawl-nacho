# transcribe.cpp 0.4.2 precompilado (cpu + vulkan)

- `bin/*.dll`: del release oficial `handy-computer/transcribe.cpp` v0.4.2,
  `transcribe-native-0.4.2-windows-x86_64-cpu-vulkan.tar.gz` (el mismo backend que usa Handy).
  No van al repo (54 MB): se bajan con `gh release download v0.4.2 -R handy-computer/transcribe.cpp`
  o se copian de `C:/Users/nachi/Projects/voz-local/bin/transcribe-native-windows-x86_64-cpu-vulkan/bin`.
- `lib/transcribe.lib`: import lib armada a mano (`dumpbin /exports transcribe.dll` -> `transcribe.def`
  -> `lib /def:transcribe.def /machine:x64`), porque el tar no trae .lib y no hay CMake para compilar.
- `lib/transcribe-link.json`: lo lee `transcribe-cpp-sys` cuando `TRANSCRIBE_DIR` apunta acá.
- `contract.json`: header_hash `f99ad4169374b8f3` = `include/transcribe.abihash` de transcribe-cpp-sys 0.4.2.
