# Changelog

## 1.2.0 – 2026-12-23

Updates, die der Desktop zeigen kann.

- **`pinkpkg pending`** nennt, was `pinkpkg upgrade` aktualisieren würde:
  Pakete von PinkStarOS mit ihrem Projekt, Pakete von Debian, jeweils mit
  installierter und neuer Version, dazu der Zeitpunkt der letzten Suche. Es
  ändert nichts und braucht kein Root. `pinkpkg pending --json` gibt dasselbe
  als eine Zeile JSON (Schema `pinkpkg-pending-v1`) aus. Orbit ab 1.4.0 zeigt
  damit ein Zeichen in der Leiste und die Seite „Aktualisierung“ in den
  Einstellungen.
- **Die Listen holt jetzt ein Timer:** `pinkpkg-refresh.timer` ruft vier
  Minuten nach dem Start und danach alle acht Stunden `pinkpkg update` auf.
  Installiert wird dabei nie etwas. Abschalten: `sudo systemctl disable --now
  pinkpkg-refresh.timer`. Auf einem System ohne systemd bleibt alles wie
  bisher.

## 1.1.3 – 2026-12-23

- **Frisch installierte Systeme.** Ein System direkt vom Installationsmedium
  hat noch keine Paketlisten von Debian. `pinkpkg install` scheiterte dort,
  sobald ein Paket von PinkStarOS etwas aus Debian brauchte („ist aber nicht
  installierbar“), bis einmal `pinkpkg update` gelaufen war. `install` holt
  die Listen jetzt selbst, wenn apt noch keine hat. Aufgefallen bei
  `pinkpkg install starsync` auf PinkStarOS 1.0.3.

## 1.1.2 – 2026-12-22

- **Lizenzen der Bibliotheken liegen bei.** `THIRD-PARTY-LICENSES` nennt jede
  eingebundene Rust-Bibliothek mit ihrem Lizenztext; das Paket bringt die
  Datei unter `/usr/share/doc/pinkpkg/` mit. `cargo about generate about.hbs
  -o THIRD-PARTY-LICENSES` schreibt sie nach jeder Änderung an `Cargo.lock`
  neu.

PinkPkg selbst arbeitet wie 1.1.1.

## 1.1.1 – 2026-12-21

Klare Meldungen, mit und ohne sudo. (1.1.0 ist nicht erschienen, alles steckt
in 1.1.1.)

- **Ohne Root sagt PinkPkg es sofort.** Jeder Befehl, der das System ändert
  (`update`, `upgrade`, `install`, `remove`, `purge`, `autoremove`, `clean`,
  `edit-sources`, `satisfy`, `build-dep` …), prüft vorher die Rechte und nennt
  den Befehl mit `sudo`, statt in apts Sperrdatei-Fehlern zu enden.
  `update` startet ohne Root nicht mehr erst apt. Was nur liest (`search`,
  `show`, `list`, `policy`, `catalog`, `download`, Simulation mit `-s`), geht
  weiter ohne Root.
- **Sprache aus Orbit.** PinkPkg spricht die Sprache, die in Orbit unter
  *Einstellungen → Sprache und Region* steht, auch unter `sudo` (dann die des
  Benutzers, der `sudo` aufgerufen hat). Steht dort „wie das System“, zählt
  die Locale, ohne Locale die des Systems, sonst Englisch. apt spricht dann
  dieselbe Sprache.
- `install`, `reinstall`, `remove` und `purge` ohne Paketnamen fragen
  „Welche Pakete?“ mit einem Beispiel, statt nichts zu tun (`-f` geht weiter
  ohne Namen).
- Fehlermeldungen des Systems auf Deutsch und Englisch („keine Berechtigung“,
  „kein Platz mehr auf dem Datenträger“ …) statt roher Rust-Texte; ohne
  Netzwerk heißt es „Keine Verbindung zu api.github.com. Ist das Netzwerk
  verbunden?“.
- Englische Meldungen beginnen einheitlich groß; ein unbekanntes Projekt
  verweist auf `pinkpkg catalog`.
- Fehlt eine Paketliste, weil GitHub nicht erreichbar war oder keine
  Abfragen mehr zuließ, sagt PinkPkg das, statt zu `pinkpkg update` zu raten.
- `pinkpkg catalog | head` und andere Pipes, die früh schließen, enden leise
  wie bei anderen Unix-Programmen, statt mit einem Absturz (Exit 101).
- Eclipse ist kein Projekt mehr: `catalog`, `update`, Manpage und
  Bash-Vervollständigung kennen es nicht mehr. Es hatte nie einen Release.
- Listen von Projekten, die nicht mehr im Katalog stehen, zählen nicht mehr mit.
  Sonst hätte jedes `upgrade` alle Projekte neu von GitHub geladen.
- Tests: `cli_test` prüft jeden Befehl ohne Root in beiden Sprachen und die
  Orbit-Sprache; `vm_test` lässt einen normalen Benutzer in Debian 13 jeden
  Befehl ohne und mit `sudo` ausführen (`--rights-only`).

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
