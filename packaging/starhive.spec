Name:           starhive
Version:        %{ver}
Release:        1%{?dist}
Summary:        A neon arcade shoot 'em up
License:        All rights reserved
URL:            https://github.com/techytj/starhive
ExclusiveArch:  x86_64
Requires:       alsa-lib, mesa-libGL, libX11, libXi, systemd-libs

%description
STARHIVE is an arcade shoot 'em up with swarm, siege, orbit, comet, gauntlet and boss
stages, procedurally rendered sprites, synthesised music, full gamepad support
and a hidden operator setup menu.

%install
install -Dm755 %{_sourcedir}/starhive %{buildroot}%{_bindir}/starhive
install -Dm644 %{_sourcedir}/starhive.desktop %{buildroot}%{_datadir}/applications/starhive.desktop
install -Dm644 %{_sourcedir}/starhive.png %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/starhive.png

%files
%{_bindir}/starhive
%{_datadir}/applications/starhive.desktop
%{_datadir}/icons/hicolor/512x512/apps/starhive.png
