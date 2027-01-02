# A package for this machine, not for Fedora's repositories: the build fetches
# the crates that Cargo.lock names and the Go that the backend asks for, so it
# needs the network or a filled cache.
%global debug_package %{nil}
# The backend comes from its own repository, at this commit and no other.
# scripts/build-rpm.sh reads it and makes Source1, with its Go modules.
%global backend_commit a0b659af1b83331f2457cd4ea28cbc58ec475ac0
%global backend_version %(echo %{backend_commit} | cut -c1-7)
%global backend_tags goolm,sqlite_fts5

Name:           unichat
Version:        0.2.0
Release:        1%{?dist}
Summary:        WhatsApp and Telegram in one window
# UniChat's own license and the backend's. Those of the crates, fonts and Go
# modules built into the programs are in the THIRD-PARTY-NOTICES files.
License:        MIT AND AGPL-3.0-or-later
URL:            https://github.com/Cruzadera/unichat
Source0:        %{name}-%{version}.tar.gz
Source1:        unichat-backend-%{backend_commit}.tar.gz

BuildRequires:  cargo >= 1.98
BuildRequires:  rust >= 1.98
BuildRequires:  gcc
# libopus, which decodes voice notes, is built into UniChat.
BuildRequires:  cmake
BuildRequires:  python3
# An older Go than go.mod asks for fetches that one.
BuildRequires:  golang >= 1.26
BuildRequires:  make
BuildRequires:  systemd-rpm-macros

# Loaded while running, so rpm does not find them by itself.
Requires:       libwayland-client
Requires:       libwayland-cursor
Requires:       libwayland-egl
Requires:       libxkbcommon
Requires:       libglvnd-egl
Requires:       libglvnd-glx
Requires:       dbus-libs
# Only in an X11 session.
Recommends:     libX11
Recommends:     libX11-xcb
Recommends:     libXcursor
Recommends:     libXi
Recommends:     libxkbcommon-x11
# Fonts, links, file dialogs and keeping the login.
Recommends:     fontconfig
Recommends:     xdg-utils
# pacat plays voice notes and audio, pw-play when it is missing, and the
# notification sounds.
Recommends:     pulseaudio-utils
Recommends:     pipewire-utils
Recommends:     sound-theme-freedesktop
# Videos are read by ffmpeg, whichever package has it.
Recommends:     /usr/bin/ffmpeg
Recommends:     /usr/bin/ffprobe
Recommends:     xdg-desktop-portal
Recommends:     gnome-keyring

%description
A desktop client for Linux that shows WhatsApp and Telegram conversations
together. The package includes its backend, unichat-backend: a separate program,
under the AGPL-3.0, with a systemd user service that installing does not enable.
The backend's source: https://github.com/Cruzadera/unichat-backend

%prep
%autosetup -a 1

%build
cargo build --release --locked -p unichat-app --target-dir target
python3 scripts/third-party-notices.py THIRD-PARTY-NOTICES.txt

cd unichat-backend
export GOTOOLCHAIN=auto
export GOFLAGS="-mod=vendor -trimpath -buildmode=pie"
export CGO_CFLAGS="$CFLAGS" CGO_LDFLAGS="$LDFLAGS"
# Telegram app keys go in from TELEGRAM_API_ID and TELEGRAM_API_HASH, if set.
make build TAGS=%{backend_tags} VERSION=%{backend_version}
python3 ../scripts/third-party-notices.py --go %{backend_tags} \
    ../THIRD-PARTY-NOTICES.unichat-backend.txt
cp LICENSE ../LICENSE.unichat-backend

%install
install -Dpm0755 target/release/unichat %{buildroot}%{_bindir}/unichat
install -Dpm0644 packaging/unichat.desktop %{buildroot}%{_datadir}/applications/unichat.desktop
install -Dpm0644 assets/unichat.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/unichat.svg
install -Dpm0755 unichat-backend/unichat-backend %{buildroot}%{_bindir}/unichat-backend
install -Dpm0644 packaging/unichat-backend.service %{buildroot}%{_userunitdir}/unichat-backend.service

%post
%systemd_user_post unichat-backend.service

%preun
%systemd_user_preun unichat-backend.service

%postun
%systemd_user_postun_with_restart unichat-backend.service

%files
%license LICENSE THIRD-PARTY-NOTICES.txt
%license LICENSE.unichat-backend THIRD-PARTY-NOTICES.unichat-backend.txt
%doc README.md
%{_bindir}/unichat
%{_bindir}/unichat-backend
%{_userunitdir}/unichat-backend.service
%{_datadir}/applications/unichat.desktop
%{_datadir}/icons/hicolor/scalable/apps/unichat.svg
