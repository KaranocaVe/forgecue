# x-release-please-start-version
%{!?version:%define version 0.6.5}
# x-release-please-end
%{!?release_num:%define release_num 1}
%global debug_package %{nil}
%global _build_id_links none

Name:           forgecue-cli
Version:        %{version}
Release:        %{release_num}%{?dist}
Summary:        Unified multi-source developer notification CLI client

License:        MIT
URL:            https://github.com/KaranocaVe/forgecue
Source0:        %{?source_tarball}%{!?source_tarball:%{name}-%{version}.tar.gz}

Recommends:     ca-certificates

%description
ForgeCue CLI is a standalone command-line developer notification client built
directly on the ForgeCue Rust SDK. It aggregates pull request reviews, CI
failures, issue mentions, Sentry alerts, Gotify push messages, and Atom/RSS
feeds across 15+ sources with structured JSON output and shell completions.

%prep
%autosetup -n %{name}-%{version}

%build
# Pre-built release binary staged via `just package-rpm`

%install
rm -rf %{buildroot}
install -Dm755 bin/forgecue %{buildroot}%{_bindir}/forgecue

if [ -f share/bash-completion/completions/forgecue ]; then
  install -Dm644 share/bash-completion/completions/forgecue \
    %{buildroot}%{_datadir}/bash-completion/completions/forgecue
fi
if [ -f share/zsh/site-functions/_forgecue ]; then
  install -Dm644 share/zsh/site-functions/_forgecue \
    %{buildroot}%{_datadir}/zsh/site-functions/_forgecue
fi
if [ -f share/fish/vendor_completions.d/forgecue.fish ]; then
  install -Dm644 share/fish/vendor_completions.d/forgecue.fish \
    %{buildroot}%{_datadir}/fish/vendor_completions.d/forgecue.fish
fi

%files
%license LICENSE THIRD_PARTY_NOTICES.md
%{_bindir}/forgecue
%dir %{_datadir}/bash-completion
%dir %{_datadir}/bash-completion/completions
%{_datadir}/bash-completion/completions/forgecue
%dir %{_datadir}/zsh
%dir %{_datadir}/zsh/site-functions
%{_datadir}/zsh/site-functions/_forgecue
%dir %{_datadir}/fish
%dir %{_datadir}/fish/vendor_completions.d
%{_datadir}/fish/vendor_completions.d/forgecue.fish

%changelog
* Tue Dec 29 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.4-1
- Release 0.6.4 (unified workspace, opt-in conflict-free global shortcut default, tokenized URL secret isolation, and Core reliability improvements)

* Sun Dec 27 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.3-1
- Release 0.6.3 (multi-platform UI/packaging fixes and 12-language localization line)

* Sat Dec 26 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.1-1
- Release 0.6.1 (macOS UI polish, distribution cleanup, refreshed showcase docs)

* Sat Dec 26 2026 ForgeCue Contributors <forgecue-packages@users.noreply.github.com> - 0.6.0-1
- Initial Fedora 44 RPM packaging for forgecue-cli
