# PinkPkg

Die Paketverwaltung von PinkStarOS. `pinkpkg` spricht apt: Jeder Befehl und
jede Option von apt funktioniert, Debian-Pakete gehen unverändert an apt. Die
Pakete der PinkStarOS-Projekte kommen dagegen direkt aus dem neuesten Release
des jeweiligen Projekts auf GitHub. Eine eigene Paketquelle braucht es dafür
nicht.

![pinkpkg catalog: alle Projekte von PinkStarOS mit ihrem neuesten Release auf GitHub](docs/catalog.svg)

```
$ sudo pinkpkg install orbit python3
Holen:1 github.com/MadeByMoritz/orbit v1.1.5 [25 Pakete]
Holen:2 github.com/MadeByMoritz/orbit v1.1.5 kryorbit 1.1.5 [2,1 MB]
…
✦ Von GitHub, geprüft (SHA-256 und Paketdaten):
  orbit          v1.1.5     25 Pakete     38,6 MB
… (ab hier apt: Zusammenfassung, Rückfrage, Installation)
```

## Was es kann

- **`pinkpkg install orbit`** installiert alle Pakete aus dem neuesten
  Orbit-Release. Einzelne Pakete gehen über ihren Namen
  (`pinkpkg install orbit-files`).
- **Debian und PinkStarOS in einem Lauf:** `pinkpkg install sputnik python3`
  holt Sputnik von GitHub, `python3` kommt aus Debian. Beides geht in *einen*
  apt-Aufruf. apt löst dabei alle Abhängigkeiten auf, und dpkg bleibt die
  einzige Liste dessen, was installiert ist.
- **Immer der neueste Release:** Bei `install` fragt PinkPkg GitHub in diesem
  Moment nach dem neuesten Release. `update` holt die Listen aller Projekte,
  und `upgrade` aktualisiert Debian und PinkStarOS zusammen.
- **Abhängigkeiten zwischen Projekten:** Braucht Daybreak `orbit-settings`,
  kommt das aus dem Orbit-Release mit.
- **Umbenennungen:** Wer noch `pinkstaros-grub-theme` und `pinkstaros-splash`
  (Sputnik 1.1.0) hat, bekommt bei `upgrade` die neuen Pakete `sputnik-grub`
  und `sputnik-splash`.
- **Aus dem Quellcode:** `pinkpkg install --source zenit` klont den Tag des
  neuesten Release, prüft den Commit, baut die Pakete mit den Build-Skripten
  des Projekts und installiert sie. `pinkpkg source --compile zenit` baut nur
  in den aktuellen Ordner, ohne zu installieren.
- **Wie apt:** `remove orbit` entfernt alle installierten Orbit-Pakete.
  `search`, `show`, `policy`, `list --upgradable`, `download` und `clean`
  zeigen auch die Pakete aus den Releases. Alles andere (`autoremove`,
  `edit-sources`, `depends` …) geht direkt an apt.
- **`pinkpkg catalog`** zeigt alle Projekte, ihren neuesten Release und was
  davon installiert ist.
- **`pinkpkg pending`** sagt, was ein `upgrade` brächte, getrennt nach
  PinkStarOS und Debian, ohne etwas zu ändern und ohne Root. Mit `--json`
  kommt eine Zeile für Programme (Schema `pinkpkg-pending-v1`); die
  Einstellungen und die Leiste von Orbit lesen sie.
- **Listen bleiben frisch:** Ein Timer holt die Listen vier Minuten nach dem
  Start und dann alle acht Stunden (`pinkpkg-refresh.timer`). Installiert
  wird dabei nichts.
- **Klare Meldungen ohne Root:** Befehle, die das System ändern, sagen ohne
  Root sofort, dass sie `sudo` brauchen, und nennen den passenden Befehl.
  Lesen (`search`, `show`, `list`, `catalog`, `-s`) geht ohne Root.
- **Deutsch und Englisch** wie in Orbit eingestellt (*Einstellungen →
  Sprache und Region*), auch unter `sudo`; bei „wie das System“ nach
  `LANG`, sonst Englisch. Ausgabe im Orbit-Look: Graphit,
  Pink nur als Akzent. Ohne Farbe bei `NO_COLOR`, in Pipes und auf `TERM=dumb`.

## Projekte

| Name | Repository | Inhalt |
|---|---|---|
| `orbit` | [orbit](https://github.com/MadeByMoritz/orbit) | Desktop: Compositor, Shell, Anmeldung, Apps |
| `sputnik` | [Sputnik-Bootmanager](https://github.com/MadeByMoritz/Sputnik-Bootmanager) | Boot-Theme und Bootsplash |
| `sanctuary` | [Sanctuary](https://github.com/MadeByMoritz/Sanctuary) | Wiederherstellung und Sicherungen |
| `daybreak` | [Daybreak](https://github.com/MadeByMoritz/Daybreak) | Willkommen und Ersteinrichtung |
| `zenit` | [Zenit](https://github.com/MadeByMoritz/Zenit) | Hardware, Treiber, Firmware |
| `pinkpkg` | [PinkPkg](https://github.com/MadeByMoritz/PinkPkg) | dieses Programm, aktualisiert sich selbst |
| `moritzedit` (`mz`) | [MoritzEdit](https://github.com/MadeByMoritz/MoritzEdit) | Dateimanager mit Editor fürs Terminal (`mzed`) |
| `moritzedit-neo` (`mz-neo`) | [MoritzEdit-Neo](https://github.com/MadeByMoritz/MoritzEdit-Neo) | grafischer Editor |
| `kosmos` | [Kosmos](https://github.com/MadeByMoritz/Kosmos) | Installer |
| `starsync` | [StarSync](https://github.com/MadeByMoritz/StarSync) | Android-Geräte verbinden |

Hat ein Projekt noch keinen Release oder keinen mit Debian-Paket, sagt
PinkPkg das. MoritzEdit-Neo veröffentlicht zum Beispiel bisher nur ein
Archiv. Sobald ein Release ein `.deb` enthält, installiert PinkPkg es von dort,
ohne eigenes Update. Die Moritz-Schriften stecken in `orbit-fonts`.

Weitere Repositories lassen sich in `/etc/pinkpkg/projects.d/*.conf`
eintragen, eine Zeile pro Projekt: `name Besitzer/Repository Beschreibung`.

## Sicherheit

- **Nichts ohne Prüfsumme.** GitHub hält für jede hochgeladene Datei eine
  SHA-256 fest. Hat ein Release `SHA256SUMS` oder `<datei>.sha256`, müssen
  beide Quellen übereinstimmen, sonst bricht PinkPkg ab. Ein Paket ganz ohne
  Prüfsumme installiert PinkPkg nicht.
- **Paketdaten müssen zum Dateinamen passen:** Name, Version und Architektur
  im `.deb` werden mit dem Release verglichen.
- **Nur aus dem eigenen Repository:** Download-Adressen müssen in die Releases
  des jeweiligen Repositorys zeigen. Erlaubt ist nur HTTPS.
- **Downloads laufen über apts eigenen Download-Code** (`apt-helper`): mit
  apts Proxy-Einstellungen und seiner `_apt`-Sandbox, ohne eigenen TLS-Stack.
- **Quellcode-Bau:** Der Klon muss genau der Commit sein, den GitHub für den
  Release-Tag nennt. Gebaut wird als der Benutzer, der `sudo` aufgerufen hat.
  Nur die Build-Abhängigkeiten installiert PinkPkg als root, und zwar über apt.
- **Keine Anmeldung, kein Token, keine Telemetrie.** GitHub erlaubt ohne
  Anmeldung 60 Abfragen pro Stunde und Adresse. `pinkpkg update` braucht eine
  pro Projekt.
- **Nachvollziehbar:** `/var/log/pinkpkg/history.log` hält jedes Paket fest,
  das aus einem Release oder einem Quellcode-Bau kam, mit Projekt, Tag und
  SHA-256.

Was die Prüfsummen *nicht* leisten: Sie liegen im selben Release wie die
Pakete. Sie schützen vor kaputten und veränderten Downloads, beweisen aber
nicht, wer den Release angelegt hat. Signierte Releases gibt es noch nicht.

## Installieren

```sh
wget https://github.com/MadeByMoritz/PinkPkg/releases/download/v1.2.0/pinkpkg_1.2.0_amd64.deb
wget https://github.com/MadeByMoritz/PinkPkg/releases/download/v1.2.0/SHA256SUMS
sha256sum --ignore-missing -c SHA256SUMS
sudo apt install ./pinkpkg_1.2.0_amd64.deb
sudo pinkpkg update
```

Danach aktualisiert sich PinkPkg mit `pinkpkg upgrade` selbst.

## Was am System passiert

| Ort | Inhalt |
|---|---|
| `/usr/bin/pinkpkg` | das Programm |
| `/var/lib/pinkpkg/lists/` | Release-Listen, eine pro Projekt |
| `/var/cache/pinkpkg/archives/` | geprüfte Pakete (`pinkpkg clean` leert) |
| `/var/cache/pinkpkg/build/` | Quellcode-Bauten |
| `/var/log/pinkpkg/history.log` | was woher kam |
| `/etc/pinkpkg/projects.d/` | zusätzliche Projekte |
| `pinkpkg-refresh.timer`, `pinkpkg-refresh.service` | holen regelmäßig die Listen (`pinkpkg update`) |

Installiert wird ausschließlich über apt und dpkg. `apt purge pinkpkg` entfernt
Listen, Cache und Log. Die installierten Pakete bleiben dabei, sie gehören dpkg.

## Bauen und prüfen

Das Bild oben ist echte Ausgabe, mit `tools/terminal_svg.py` aus einem
Pseudo-Terminal gezeichnet und in MoritzCode gesetzt.

```sh
cargo fetch --locked
cargo test --locked                 # Versionsvergleich, Abhängigkeiten, Prüfsummen, Optionen
cargo build --locked
python3 -B tests/cli_test.py        # gegen einen lokalen GitHub-Ersatz, ohne root und Netz
sh packaging/build.sh               # dist/pinkpkg_<version>_<arch>.deb
python3 -B tests/vm_test.py         # echtes Debian 13 in QEMU gegen das echte GitHub
```

`tests/cli_test.py` spielt GitHub mit einem kleinen HTTP-Server nach und
ersetzt apt durch ein Skript, das die Aufrufe mitschreibt. Getestet wird damit:
Projekt- und Einzelinstallation, Abhängigkeiten über Projekte hinweg, beide
Prüfsummenquellen, die Ablehnung von fehlenden oder widersprüchlichen
Prüfsummen, von veränderten Dateien und von falschen Paketdaten, Umbenennungen
beim Upgrade, `remove`, `search`, `show`, `policy`, `list`, `download` und
die Weitergabe an apt.

`tests/vm_test.py` startet das offizielle Debian-13-Cloud-Image in QEMU,
installiert das Paket und arbeitet dort mit den echten Releases auf GitHub.

## Stand

| Was | Stand |
|---|---|
| apt-Befehle, Weitergabe an apt | **verifiziert** (`cli_test`, Debian 13 in QEMU) |
| Jeder Befehl als normaler Benutzer ohne und mit `sudo`, Deutsch und Englisch, Sprache aus Orbit | **verifiziert** (`cli_test`, Debian 13 in QEMU: `vm_test.py --rights-only`) |
| `update`: apt und alle Projekt-Releases | **verifiziert** (Debian 13, echtes GitHub) |
| Installation aus GitHub-Releases, zusammen mit Debian-Paketen | **verifiziert** (Debian 13: MoritzEdit + `tree` in einem apt-Lauf) |
| Orbit komplett (25 Pakete) gegen Debian 13 | **verifiziert** als Simulation (`install -s orbit`); echte Desktop-Installation nicht im Test |
| Upgrade Sputnik 1.1.0 → `sputnik-grub`/`sputnik-splash` 1.1.1 | **verifiziert** (Debian 13, mit allen Debian-Updates im selben Lauf) |
| `remove` eines Projekts | **verifiziert** (Debian 13) |
| Ablehnung fehlender/falscher Prüfsummen, veränderter Dateien, falscher Paketdaten | **verifiziert** (`cli_test`) |
| Abhängigkeiten über Projekte hinweg | **verifiziert** (`cli_test`) |
| Quellcode-Bau Zenit, Daybreak, Sanctuary, Sputnik | **verifiziert** (`pinkpkg source --compile`, Build-Abhängigkeiten wie im Rezept) |
| `install --source` in Debian 13 als sudo-Benutzer | **verifiziert** (Zenit: rustup und Build-Abhängigkeiten aus Debian, Klon und Bau als Benutzer, Installation über apt) |
| Quellcode-Bau Orbit | implementiert, nutzt Orbits eigenes `dev/deb/inside.sh`; noch **nicht** durchgebaut |
| Quellcode-Bau MoritzEdit, MoritzEdit-Neo | **offen**: MoritzEdit baut seine Pakete nur zusammen mit Windows und ARM, Neo hat noch kein Debian-Paket |
| Signierte Releases | **offen** |
| Statusoberfläche in Orbit | **geplant** |

Die ausführliche Anforderungs- und Sicherheitsdokumentation steht in
[docs/specification.md](docs/specification.md).

## Lizenz

[Moritz Open License (MOL) 1.0](LICENSE). Die Lizenzen der eingebundenen Bibliotheken stehen in [THIRD-PARTY-LICENSES](THIRD-PARTY-LICENSES) und im Paket unter `/usr/share/doc/pinkpkg/`.
