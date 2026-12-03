Name:       harbour-translate
Summary:    Offline voice translator (selectable language pair)
Version:    1.0.1
Release:    13
Group:      Qt/Qt
License:    MIT
URL:        https://github.com/boshtannik/harbour-translate
Source0:    %{name}-%{version}.tar.bz2
Requires:   sailfishsilica-qt5 >= 0.10.9
Requires:   libsailfishapp
Requires:   qt5-qtdeclarative-import-multimedia
BuildRequires:  rust
BuildRequires:  cargo
BuildRequires:  pkgconfig(Qt5Core)
BuildRequires:  pkgconfig(Qt5Qml)
BuildRequires:  pkgconfig(Qt5Quick)
BuildRequires:  pkgconfig(sailfishapp)

# RPM must not strip the bundle: brp-strip corrupts the Rust binary's dynamic
# symbol table and the QML bridge stops loading.
%global debug_package %{nil}
%global __strip /bin/true

# Heavy *helper* payload (whisper-cli, piper) lives under the payloaddir on the
# /home partition (large separate filesystem); only the /usr/libexec symlink is
# in /usr. The app addresses helpers by absolute /usr/libexec paths.
#
# NOTE: the GUI launcher MUST stay a real file in /usr/bin: libsailfishapp
# derives the app data dir from the executable's directory, so a symlinked
# launcher would look for QML under /home/share → white screen.
%define payloaddir /home/%{name}

%description
Offline voice translator for Sailfish OS: choose a pair of languages, then pass
one phone between two people. Each holds a microphone button labelled with
their language; the app recognises the phrase, translates it into the other
language and shows it in the corresponding chat. Two chats, swipe to switch,
history of past conversations, optional playback via the speaker icon. No
network, no accounts: all processing runs on the device.

# - PREP -----------------------------------------------------------------------
%prep
%setup -q -n %{name}-%{version}

# - BUILD ----------------------------------------------------------------------
%build
MODE="${MBUILD_MODE:-debug}"
echo "harbour-translate: MBUILD_MODE=$MODE"
# Версия в Settings — вместе с RPM Release (например, 1.0.1-4).
export HT_BUILD_VERSION="%{version}-%{release}"
export QMAKE=/usr/lib64/qt5/bin/qmake
export SB2_RUST_TARGET_TRIPLE=aarch64-unknown-linux-gnu
export CC_aarch64_unknown_linux_gnu=aarch64-meego-linux-gnu-gcc
export CXX_aarch64_unknown_linux_gnu=aarch64-meego-linux-gnu-g++
export AR_aarch64_unknown_linux_gnu=aarch64-meego-linux-gnu-ar
case "$MODE" in
  release)
    export RUSTFLAGS="-Clink-arg=-Wl,-z,relro,-z,now -Ccodegen-units=1 -Clink-arg=-rdynamic"
    export CARGO_INCREMENTAL=0
    export CARGO_TARGET_DIR=/home/mersdk/cargo-cache/cargo/release
    cargo build --release --features mt -j 1
    ;;
  *)
    export RUSTFLAGS="-Clink-arg=-Wl,-z,relro,-z,now -Clink-arg=-rdynamic -Copt-level=1"
    export CARGO_INCREMENTAL=1
    export CARGO_TARGET_DIR=/home/mersdk/cargo-cache/cargo/debug
    cargo build --features mt -j 1
    ;;
esac

# whisper.cpp: static whisper-cli with the --audio-ctx patch (FUTO approach:
# the encoder window is trimmed to the recording instead of always 1500 frames,
# ~2× faster recognition). Prepared by mbuild.sh (symlink into third_party).
cd third_party/whisper.cpp
make -j1 \
  UNAME_M=generic \
  CC=aarch64-meego-linux-gnu-gcc CXX=aarch64-meego-linux-gnu-g++ \
  AR=aarch64-meego-linux-gnu-ar \
  main || true
test -x main
ls -l main

# Piper (TTS): ready-made aarch64 build from the cache (downloaded by mbuild.sh).
test -x /home/mersdk/cargo-cache/piper-aarch64/piper/piper
ls -l /home/mersdk/cargo-cache/piper-aarch64/piper

# - INSTALL --------------------------------------------------------------------
%install
MODE="${MBUILD_MODE:-debug}"
rm -rf %{buildroot}
install -Dm 755 /home/mersdk/cargo-cache/cargo/$MODE/aarch64-unknown-linux-gnu/$MODE/harbour-translate -t %{buildroot}%{_bindir}
PAYLOAD=%{buildroot}%{payloaddir}
install -Dm 755 third_party/whisper.cpp/main $PAYLOAD/whisper-cli
mkdir -p $PAYLOAD/piper
cp -a /home/mersdk/cargo-cache/piper-aarch64/piper/. $PAYLOAD/piper/
# /usr/libexec/<name> — симлинк на payloaddir; приложение ищет хелперы через него.
install -d %{buildroot}%{_libexecdir}
ln -s %{payloaddir} %{buildroot}%{_libexecdir}/%{name}
# Иконки во всех рекомендованных размерах.
for size in 86x86 108x108 128x128 172x172; do
  install -Dm 644 icons/$size/harbour-translate.png \
    %{buildroot}%{_datadir}/icons/hicolor/$size/apps/harbour-translate.png
done
install -Dm 644 harbour-translate.desktop -t %{buildroot}%{_datadir}/applications
install -d %{buildroot}%{_datadir}/%{name}
cp -r qml %{buildroot}%{_datadir}/%{name}/qml

desktop-file-install --delete-original    \
  --dir %{buildroot}%{_datadir}/applications    \
   %{buildroot}%{_datadir}/applications/*.desktop

# - CHECK ----------------------------------------------------------------------
%check
MODE="${MBUILD_MODE:-debug}"
if nm -D /home/mersdk/cargo-cache/cargo/$MODE/aarch64-unknown-linux-gnu/$MODE/harbour-translate | grep " T main$" > /dev/null ; then
  echo "main symbol exists"
else
  echo "main symbol is missing"
  exit 1
fi

# - FILES ----------------------------------------------------------------------
%files
%defattr(-,root,root,-)
%{payloaddir}
%{_bindir}/harbour-translate
%{_libexecdir}/%{name}
%{_datadir}/%{name}/qml
%{_datadir}/applications/%{name}.desktop
%{_datadir}/icons/hicolor/86x86/apps/%{name}.png
%{_datadir}/icons/hicolor/108x108/apps/%{name}.png
%{_datadir}/icons/hicolor/128x128/apps/%{name}.png
%{_datadir}/icons/hicolor/172x172/apps/%{name}.png

# - SCRIPTLETS -----------------------------------------------------------------
# $1 == 0 means the package is being erased, not upgraded. Remove everything the
# app downloaded for the user: own models, cache (recordings, speech, log) and
# settings/history. shared ~/.local/share/harbour-opencode is never touched.
%postun
if [ "$1" = "0" ]; then
  for home in /home/*; do
    [ -d "$home" ] || continue
    rm -rf -- "$home/.local/share/harbour-translate"
    rm -rf -- "$home/.cache/harbour-translate"
    rm -rf -- "$home/.config/harbour-translate"
  done
fi
