# Changelog

## Unveröffentlicht

- Eclipse ist kein Projekt mehr: `catalog`, `update`, Manpage und
  Bash-Vervollständigung kennen es nicht mehr. Es hatte nie einen Release.
- Listen von Projekten, die nicht mehr im Katalog stehen, zählen nicht mehr mit.
  Sonst hätte jedes `upgrade` alle Projekte neu von GitHub geladen.

## 1.0.0 – 2026-12-21

Erste Version.

- `pinkpkg` spricht apt: alle Befehle und Optionen, Debian-Pakete gehen
  unverändert an apt, unbekannte Befehle ebenso.
- Pakete der PinkStarOS-Projekte (Orbit, Sputnik, Sanctuary, Daybreak, Zenit,
  PinkPkg, MoritzEdit, MoritzEdit-Neo, Kosmos, StarSync, Eclipse) kommen aus
  dem neuesten GitHub-Release. Ein Projektname steht für alle seine Pakete.
- Prüfung vor jeder Installation: SHA-256 aus GitHubs Datei-Digest und, falls
  vorhanden, `SHA256SUMS` oder `<datei>.sha256`, die übereinstimmen müssen;
  Paketname, Version und Architektur im Paket müssen zum Dateinamen passen.
- Release-Pakete und Debian-Pakete laufen in einem apt-Aufruf; Abhängigkeiten
  auf Pakete anderer Projekte kommen aus deren Releases.
- `update` und `upgrade` umfassen Debian und PinkStarOS; Sputniks alte
  Paketnamen (`pinkstaros-grub-theme`, `pinkstaros-splash`) wechseln beim
  Upgrade zu `sputnik-grub` und `sputnik-splash`.
- `install --source` baut den neuesten Release aus dem Quellcode (Klon des
  Tags, Commit geprüft, Bau als sudo-Benutzer) und installiert das Ergebnis;
  `source [--compile]` holt und baut in den aktuellen Ordner.
- `remove`, `search`, `show`, `policy`, `list --upgradable`, `download`,
  `clean` und `catalog` kennen die Release-Pakete.
- Deutsch und Englisch, Ausgabe im Orbit-Look, Manpage, Bash-Vervollständigung,
  Verlauf in `/var/log/pinkpkg/history.log`, weitere Projekte über
  `/etc/pinkpkg/projects.d/`.
