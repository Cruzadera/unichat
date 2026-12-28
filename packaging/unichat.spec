# A package for this machine, not for Fedora's repositories: the build fetches
# the crates that Cargo.lock names, so it needs the network or a filled cache.
%global debug_package %{nil}

Name:           unichat
Version:        0.1.0
Release:        1%{?dist}
Summary:        WhatsApp and Telegram in one window
# UniChat's own license. Those of the crates and fonts built into the program
# are in THIRD-PARTY-NOTICES.txt.
License:        MIT
URL:            https://github.com/Cruzadera/unichat
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo >= 1.98
BuildRequires:  rust >= 1.98
BuildRequires:  gcc
BuildRequires:  python3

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
# Plays the notification sounds.
Recommends:     pipewire-utils
Recommends:     sound-theme-freedesktop
Recommends:     xdg-desktop-portal
Recommends:     gnome-keyring

%description
A desktop client for Linux that shows WhatsApp and Telegram conversations
together, through a Matrix backend such as TuiMessenger's, which is not part
of this package.

%prep
%autosetup

%build
cargo build --release --locked -p unichat-app --target-dir target
python3 scripts/third-party-notices.py THIRD-PARTY-NOTICES.txt

%install
install -Dpm0755 target/release/unichat %{buildroot}%{_bindir}/unichat
install -Dpm0644 packaging/unichat.desktop %{buildroot}%{_datadir}/applications/unichat.desktop
install -Dpm0644 assets/unichat.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/unichat.svg

%files
%license LICENSE THIRD-PARTY-NOTICES.txt
%doc README.md
%{_bindir}/unichat
%{_datadir}/applications/unichat.desktop
%{_datadir}/icons/hicolor/scalable/apps/unichat.svg
