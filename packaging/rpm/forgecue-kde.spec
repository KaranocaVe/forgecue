# x-release-please-start-version
%{!?version:%define version 0.6.6}
# x-release-please-end
%{!?release_num:%define release_num 1}
%global debug_package %{nil}
%global _build_id_links none

# libforgecue_cabi.so is a private Rust cdylib without SONAME bundled with forgecue-kde.
# Exclude it from automatic RPM Provides/Requires generation while keeping all system Qt6/KF6 deps.
%global __provides_exclude_from ^(%{_libdir}/forgecue-kde/|%{_prefix}/lib/).*\.so$
%global __requires_exclude ^libforgecue_cabi\.so.*$

Name:           forgecue-kde
Version:        %{version}
Release:        %{release_num}%{?dist}
Summary:        Native KDE Plasma 6 (Qt 6 + Kirigami 6) developer notification hub

License:        MIT
URL:            https://github.com/KaranocaVe/forgecue
Source0:        %{?source_tarball}%{!?source_tarball:%{name}-%{version}.tar.gz}

Requires:       qt6-qtbase >= 6.6
Requires:       qt6-qtdeclarative >= 6.6
Requires:       qt6-qtsvg >= 6.6
Requires:       kf6-kirigami
Requires:       kf6-kirigami-addons
Requires:       kf6-kstatusnotifieritem
Requires:       kf6-knotifications
Requires:       kf6-kwindowsystem
Requires:       kf6-kiconthemes
Requires:       kf6-kcolorscheme
Requires:       kf6-ki18n
Requires:       kf6-kcoreaddons
Requires:       kf6-kconfig
Requires:       kf6-qqc2-desktop-style
Requires:       breeze-icon-theme
Requires:       hicolor-icon-theme

Recommends:     plasma-breeze-qt6
Recommends:     plasma-integration
Recommends:     xdg-utils

%description
ForgeCue brings pull request reviews, CI failures, issue mentions, Sentry
alerts, Gotify push messages, and Atom/RSS release feeds together into a
fast, native KDE Plasma 6 desktop inbox built with Qt 6, Kirigami 6, and
Breeze.

%prep
%autosetup -n %{name}-%{version}

%build
# Pre-built release binary and private libforgecue_cabi.so staged via `just package-rpm`

%install
rm -rf %{buildroot}
install -Dm755 bin/forgecue-kde %{buildroot}%{_bindir}/forgecue-kde

: > cabi.files
if command -v patchelf >/dev/null 2>&1; then
  install -Dm755 lib/libforgecue_cabi.so \
    %{buildroot}%{_libdir}/forgecue-kde/libforgecue_cabi.so
  patchelf --set-rpath '$ORIGIN/../%{_lib}/forgecue-kde' \
    %{buildroot}%{_bindir}/forgecue-kde
  echo '%%dir %{_libdir}/forgecue-kde' >> cabi.files
  echo '%{_libdir}/forgecue-kde/libforgecue_cabi.so' >> cabi.files
else
  install -Dm755 lib/libforgecue_cabi.so \
    %{buildroot}%{_prefix}/lib/libforgecue_cabi.so
  echo '%{_prefix}/lib/libforgecue_cabi.so' >> cabi.files
fi

install -Dm644 share/applications/org.forgecue.kde.desktop \
  %{buildroot}%{_datadir}/applications/org.forgecue.kde.desktop
install -Dm644 share/metainfo/org.forgecue.kde.metainfo.xml \
  %{buildroot}%{_datadir}/metainfo/org.forgecue.kde.metainfo.xml
install -Dm644 share/knotifications6/forgecue.notifyrc \
  %{buildroot}%{_datadir}/knotifications6/forgecue.notifyrc
install -Dm644 share/icons/hicolor/scalable/apps/org.forgecue.kde.svg \
  %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/org.forgecue.kde.svg
if [ -d share/locale ]; then
  mkdir -p %{buildroot}%{_datadir}/locale
  cp -a share/locale/. %{buildroot}%{_datadir}/locale/
fi

%files -f cabi.files
%license LICENSE THIRD_PARTY_NOTICES.md
%{_bindir}/forgecue-kde
%{_datadir}/applications/org.forgecue.kde.desktop
%{_datadir}/metainfo/org.forgecue.kde.metainfo.xml
%dir %{_datadir}/knotifications6
%{_datadir}/knotifications6/forgecue.notifyrc
%{_datadir}/icons/hicolor/scalable/apps/org.forgecue.kde.svg
%{_datadir}/locale/*/LC_MESSAGES/forgecue-kde.mo

%changelog
* Tue Dec 29 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.4-1
- Release 0.6.4 (C99 ABI 0.7.0 via shared forgecue-bridge, removed private QML internals & model resets, gated demo harness, modular QML views)

* Sun Dec 27 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.3-1
- Release 0.6.3 (12-language KF6::I18n localization, QQuickMenu crash fix, live Breeze theme switching, and Qt SVG/Breeze palette bundling)

* Sat Dec 26 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.1-1
- Release 0.6.1 (clean loopback display labels, 2x HiDPI demo captures, updated metainfo)

* Sat Dec 26 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.0-1
- Initial Fedora 44 RPM packaging for forgecue-kde
