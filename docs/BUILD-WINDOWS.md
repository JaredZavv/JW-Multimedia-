# Compilar para Windows desde Linux

El proyecto se compila para **Windows x64 (MSVC)** usando `cargo-xwin`. No se
necesita una máquina Windows. El empaquetado se hace con **NSIS**, que produce
un único instalador `.exe`.

> El instalador `.msi` (WiX) no se puede generar desde Linux; para eso hace
> falta compilar en Windows.

## Resultado

```text
dist/JW-Multimedia-Plus-<versión>-windows-x64-setup.exe     instalador (un solo archivo)
dist/JW-Multimedia-Plus-<versión>-windows-x64-portable.exe  ejecutable portable
```

El instalador es por usuario (no pide administrador), incluye selector de idioma
(Español / English) y el bootstrapper de WebView2. El ejecutable portable se puede copiar y ejecutar
directamente en Windows 10/11 con WebView2 (Edge) instalado.

## Preparación (una sola vez)

```bash
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin --locked
```

### LLVM (clang-cl, lld-link, llvm-lib, llvm-rc)

En Fedora/RHEL se pueden extraer los RPM sin root:

```bash
mkdir -p /tmp/win-rpms ~/.local/opt/llvm-cross
cd /tmp/win-rpms
dnf download clang lld lld-libs llvm
for r in clang-*.x86_64.rpm lld-*.x86_64.rpm lld-libs-*.x86_64.rpm llvm-*.x86_64.rpm; do
  rpm2cpio "$r" | cpio -idmu --no-absolute-filenames -D ~/.local/opt/llvm-cross
done
```

### NSIS

```bash
mkdir -p /tmp/nsis-rpms ~/.local/opt/nsis
cd /tmp/nsis-rpms
dnf download mingw-nsis-base mingw64-nsis mingw32-nsis
for r in mingw-nsis-base-*.rpm mingw64-nsis-*.rpm mingw32-nsis-*.rpm; do
  rpm2cpio "$r" | cpio -idmu --no-absolute-filenames -D ~/.local/opt/nsis
done
```

## Compilar

```bash
cd ruta/al/proyecto
./scripts/build-windows.sh
```

El script:

- añade LLVM y NSIS al `PATH`,
- define `NSISDIR`,
- limita la compilación a un job para no agotar la RAM,
- crea el `stdalign.h` que falta en el CRT de `cargo-xwin` (lo necesita `ring`),
- y copia los artefactos a `dist/`.

## Notas

- La primera compilación descarga el SDK/CRT de Windows con `cargo-xwin`
  (queda en `~/.cache/cargo-xwin`) y el bootstrapper de WebView2.
- El instalador no está firmado digitalmente. Windows SmartScreen puede mostrar
  un aviso la primera vez; es normal.
- El aviso de `__TAURI_BUNDLE_TYPE` solo afecta al plugin de actualizaciones,
  que este proyecto no usa.
