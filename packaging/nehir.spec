Name: nehir
Version: %{nehir_version}
Release: 1
Summary: Multi-connection download manager
License: MIT
URL: https://github.com/MustafaKemal0146/nehir
Requires: (webkit2gtk4.1 or libwebkit2gtk-4_1-0)
Requires: (gtk3 or libgtk-3-0)
Requires: (libayatana-appindicator-gtk3 or libayatana-appindicator3-1 or libappindicator-gtk3 or libappindicator3-1)
Requires: xdg-utils python3 openssl
%global debug_package %{nil}
%description
Nehir integrates browser downloads with a Linux desktop queue.
%install
mkdir -p %{buildroot}
cp -a %{_sourcedir}/usr %{_sourcedir}/etc %{buildroot}/
find %{buildroot} -type f -printf '/%%P\n' > %{_topdir}/files
%files -f %{_topdir}/files
