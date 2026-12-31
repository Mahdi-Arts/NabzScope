# Candidate only; component metadata-based binary expression, pending actual link/notice review.
%{!?tlig_license:%global tlig_license MIT AND Apache-2.0 AND BSD-2-Clause AND BSD-3-Clause AND ISC AND Zlib AND Unicode-3.0 AND Unlicense AND OFL-1.1 AND CDLA-Permissive-2.0}
%global debug_package %{nil}
Name:           nabzscope
Version:        0.2.0
Release:        1%{?dist}
Summary:        Linux system monitor, recorder and benchmark (NabzScope)
License:        %{tlig_license}
URL:            https://github.com/Mahdi-Arts/NabzScope
Source0:        nabzscope-%{version}.tar.gz
ExclusiveArch:  x86_64
BuildRequires:  rust >= 1.95
BuildRequires:  cargo >= 1.95
BuildRequires:  gcc
BuildRequires:  make
BuildRequires:  pkgconf-pkg-config
BuildRequires:  desktop-file-utils
BuildRequires:  curl
BuildRequires:  mesa-vulkan-drivers
BuildRequires:  vulkan-loader
BuildRequires:  libxkbcommon
BuildRequires:  libwayland-client
BuildRequires:  fontconfig
BuildRequires:  google-noto-sans-vf-fonts
BuildRequires:  google-noto-sans-cjk-vf-fonts
BuildRequires:  google-noto-sans-devanagari-vf-fonts
BuildRequires:  paktype-naskh-basic-fonts
BuildRequires:  xorg-x11-server-Xvfb
BuildRequires:  xorg-x11-xauth
Requires:       libwayland-client
Requires:       libxkbcommon
Requires:       libxkbcommon-x11
Requires:       vulkan-loader
Requires:       mesa-vulkan-drivers
Requires:       fontconfig
Requires:       google-noto-sans-vf-fonts
Requires:       google-noto-sans-cjk-vf-fonts
Requires:       google-noto-sans-devanagari-vf-fonts
Requires:       paktype-naskh-basic-fonts
Requires:       hwdata
Requires:       xdg-utils
Conflicts:      tlig-benchmark
Conflicts:      tlig-benchmark-mahdiyar

%description
Native on-demand graphical monitor, recorder and benchmark for Linux.
Uses the NabzScope desktop identity and preserves the upstream MIME type and data paths. No system service is installed.

%package memory-helper
Summary: Restricted optional native memory-maintenance helper for NabzScope
Requires: polkit
%description memory-helper
Optional administrator-authorized maintenance of zram0 and file page cache. No passwordless authorization enabled by this package.

%prep
%autosetup -n nabzscope-%{version}

%build
export CARGO_HOME="$PWD/.cargo-home"
export CARGO_NET_OFFLINE=true
cargo build --release --frozen -j 2

%install
make install DESTDIR="%{buildroot}" PREFIX="%{_prefix}"
desktop-file-validate "%{buildroot}%{_datadir}/applications/io.github.Mahdi_Arts.NabzScope.desktop"
install -Dm755 target/release/nabzscope-memory-helper "%{buildroot}%{_libexecdir}/nabzscope-memory-helper"
install -Dm644 integrations/memory-maintenance/io.github.Mahdi_Arts.NabzScope.memory.policy "%{buildroot}%{_datadir}/polkit-1/actions/io.github.Mahdi_Arts.NabzScope.memory.policy"

%check
export CARGO_HOME="$PWD/.cargo-home"
export CARGO_NET_OFFLINE=true
export XDG_DATA_HOME="$PWD/target/test-home/data"
export XDG_CONFIG_HOME="$PWD/target/test-home/config"
export XDG_CACHE_HOME="$PWD/target/test-home/cache"
export XDG_RUNTIME_DIR="$PWD/target/test-home/runtime"
mkdir -p "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
cargo test --release --frozen -j 2 --lib --bins --test cli -- --test-threads=1
# Exercise rendering on a disposable software-Vulkan display. A failure is a CI failure.
xvfb-run -a env LIBGL_ALWAYS_SOFTWARE=1 WGPU_BACKEND=vulkan cargo test --release --frozen -j 2 --test pages -- --test-threads=1

%files
%license LICENSE assets/fonts/*-OFL.txt assets/fonts/*-MIT.txt THIRD_PARTY_LICENSES
%doc assets/fonts/egui-icons-provenance.txt
%doc README.md
%{_bindir}/nabzscope
%{_datadir}/applications/io.github.Mahdi_Arts.NabzScope.desktop
%{_datadir}/icons/hicolor/scalable/apps/io.github.Mahdi_Arts.NabzScope.svg
%{_datadir}/mime/packages/io.github.Mahdi_Arts.NabzScope.xml

%files memory-helper
%license LICENSE
%{_libexecdir}/nabzscope-memory-helper
%{_datadir}/polkit-1/actions/io.github.Mahdi_Arts.NabzScope.memory.policy
