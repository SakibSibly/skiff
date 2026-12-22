# Source-built spec for COPR / Fedora-style builds. Unlike `cargo tauri build --bundles rpm` it does not
# ship Tauri's prebuilt GStreamer plugin. Offline build: Rust crates come from Source1 (cargo vendor) and the
# frontend from Source2 (built ui/dist). Generate the sources with packaging/make-sources.sh.
%global appid dev.skiff.app

# Vendored crate sources contain `#![...]` lines that brp-mangle-shebangs mistakes for shebangs; don't ship them
# as debugsource.
%undefine _debugsource_packages
%global __brp_mangle_shebangs_exclude_from ^%{_usrsrc}/debug/.*$

Name:           skiff
Version:        0.1.0
Release:        1%{?dist}
Summary:        Fast, local-first SSH client with SFTP
License:        GPL-3.0-or-later
URL:            https://github.com/SakibSibly/skiff
Source0:        %{name}-%{version}.tar.gz
Source1:        %{name}-%{version}-vendor.tar.zst
Source2:        %{name}-%{version}-ui.tar.zst

ExclusiveArch:  x86_64 aarch64

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  gcc-c++
BuildRequires:  make
BuildRequires:  cmake
BuildRequires:  zstd
BuildRequires:  desktop-file-utils
BuildRequires:  libappstream-glib
BuildRequires:  pkgconfig(webkit2gtk-4.1)
BuildRequires:  pkgconfig(gtk+-3.0)
BuildRequires:  pkgconfig(libsecret-1)
BuildRequires:  pkgconfig(sqlite3)
BuildRequires:  pkgconfig(openssl)

Requires:       hicolor-icon-theme
Recommends:     gnome-keyring
Recommends:     jetbrains-mono-fonts

%description
Skiff is a polished SSH client: host manager with groups and tags, tabbed terminals,
password, key and agent authentication, strict known_hosts checking, an SFTP browser with
drag-and-drop uploads and a transfer queue, and credentials kept in the system keyring.
It is local-first: no account and no telemetry.

%prep
%autosetup -n %{name}-%{version}
tar --zstd -xf %{SOURCE1}
mkdir -p ui
tar --zstd -xf %{SOURCE2} -C ui
mkdir -p .cargo
cat > .cargo/config.toml <<'CFG'
[source.crates-io]
replace-with = "vendored-sources"
[source.vendored-sources]
directory = "vendor"
CFG

%build
export CARGO_HOME=%{_builddir}/cargo-home
cargo build --release --offline --locked -p skiff --features tauri/custom-protocol

%install
install -Dpm 0755 target/release/skiff %{buildroot}%{_bindir}/skiff

# Desktop entry (rendered from the same template the Tauri bundler uses)
sed -e 's/{{name}}/Skiff/' \
    -e 's/{{comment}}/Modern SSH client with SFTP/' \
    -e 's/{{exec}}/skiff/' \
    -e 's/{{icon}}/skiff/' \
    packaging/skiff.desktop > skiff.desktop
install -Dpm 0644 skiff.desktop %{buildroot}%{_datadir}/applications/%{appid}.desktop

install -Dpm 0644 packaging/%{appid}.metainfo.xml %{buildroot}%{_metainfodir}/%{appid}.metainfo.xml
sed -i 's|<launchable type="desktop-id">Skiff.desktop</launchable>|<launchable type="desktop-id">%{appid}.desktop</launchable>|' \
    %{buildroot}%{_metainfodir}/%{appid}.metainfo.xml

install -Dpm 0644 src-tauri/icons/source.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/skiff.svg
install -Dpm 0644 src-tauri/icons/32x32.png   %{buildroot}%{_datadir}/icons/hicolor/32x32/apps/skiff.png
install -Dpm 0644 src-tauri/icons/128x128.png %{buildroot}%{_datadir}/icons/hicolor/128x128/apps/skiff.png
install -Dpm 0644 src-tauri/icons/icon.png    %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/skiff.png

%check
export CARGO_HOME=%{_builddir}/cargo-home
# Network-free unit tests; the sshd integration tests need a container and are skipped.
cargo test --release --offline --locked -p skiff-core --lib
./target/release/skiff --version | grep -q '^skiff %{version}$'
desktop-file-validate %{buildroot}%{_datadir}/applications/%{appid}.desktop
appstream-util validate-relax --nonet %{buildroot}%{_metainfodir}/%{appid}.metainfo.xml || :

%files
%license LICENSE
%doc README.md
%{_bindir}/skiff
%{_datadir}/applications/%{appid}.desktop
%{_metainfodir}/%{appid}.metainfo.xml
%{_datadir}/icons/hicolor/*/apps/skiff.*

%changelog
* Tue Dec 01 2026 Skiff contributors <noreply@example.invalid> - 0.1.0-1
- Initial package
