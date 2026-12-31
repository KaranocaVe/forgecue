# x-release-please-start-version
%{!?version:%define version 0.6.5}
# x-release-please-end
%{!?release_num:%define release_num 1}
%global debug_package %{nil}
%global _build_id_links none

Name:           forgecue-gnome
Version:        %{version}
Release:        %{release_num}%{?dist}
Summary:        Native GNOME (GTK 4 + Libadwaita) developer notification inbox

License:        MIT
URL:            https://github.com/KaranocaVe/forgecue
Source0:        %{?source_tarball}%{!?source_tarball:%{name}-%{version}.tar.gz}

Requires:       gtk4 >= 4.16
Requires:       libadwaita >= 1.7
Requires:       adwaita-icon-theme
Requires:       gsettings-desktop-schemas
Requires:       hicolor-icon-theme

Recommends:     gnome-keyring
Recommends:     xdg-utils

%description
ForgeCue brings pull request reviews, CI failures, issue mentions, Sentry
alerts, Gotify push messages, and Atom/RSS release feeds together into a
fast, native GNOME desktop inbox built with GTK 4 and Libadwaita.

%prep
%autosetup -n %{name}-%{version}

%build
# Pre-built release binary staged via `just package-rpm`

%install
rm -rf %{buildroot}
install -Dm755 bin/forgecue-gnome %{buildroot}%{_bindir}/forgecue-gnome
install -Dm644 share/applications/io.forgecue.Gnome.desktop \
  %{buildroot}%{_datadir}/applications/io.forgecue.Gnome.desktop
install -Dm644 share/metainfo/io.forgecue.Gnome.metainfo.xml \
  %{buildroot}%{_datadir}/metainfo/io.forgecue.Gnome.metainfo.xml
install -Dm644 share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg \
  %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg
if [ -d share/locale ]; then
  mkdir -p %{buildroot}%{_datadir}/locale
  cp -a share/locale/. %{buildroot}%{_datadir}/locale/
fi

%files
%license LICENSE THIRD_PARTY_NOTICES.md
%{_bindir}/forgecue-gnome
%{_datadir}/applications/io.forgecue.Gnome.desktop
%{_datadir}/metainfo/io.forgecue.Gnome.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg
%{_datadir}/locale/*/LC_MESSAGES/forgecue-gnome.mo

%changelog
* Tue Dec 29 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.4-1
- Release 0.6.4 (unified root Cargo workspace, resource leak fixes, async config & Core burst delivery planner, gated demo harness)

* Sun Dec 27 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.3-1
- Release 0.6.3 (12-language GNU gettext localization, narrow preferences fix, sync widget churn and OAuth Device Flow improvements)

* Sat Dec 26 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.1-1
- Release 0.6.1 (2x HiDPI demo captures, distribution cleanup, updated metainfo)

* Sat Dec 26 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.0-1
- Initial Fedora 44 RPM packaging for forgecue-gnome
