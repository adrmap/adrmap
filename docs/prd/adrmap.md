# PRD: adrmap – Rust alapú log4brains alternatíva

## Cél

Egy aktívan karbantartott, Rust-ban írt CLI (`adrmap`), amivel Architecture Decision Recordokat (ADR) lehet létrehozni és kezelni, lokálisan élő preview-ban böngészni, és kereshető statikus weboldalként publikálni. A projekt az `adrmap` GitHub org alatt él, így ha elterjed, a jogosultságok és az ownership kézben tarthatók.

## Probléma

- A log4brains gyakorlatilag abandoned, a függőségei elavultak; a forkok sem fejlődnek érdemben, és az ownershipet nem lehetett átvenni.
- Workshopokon kell egy ajánlható ADR tooling; egy elhagyott projektet nehéz jó szívvel ajánlani.
- Hiányzó funkciók (pl. jobb, elgépelés-tűrő keresés és metaadat-szűrés).
- Cél egy saját, Rust-os eszköz, ami nem kerül megint ugyanebbe a helyzetbe.

## Felhasználók és útvonalak

_(kiegészítés alatt)_

- **Fejlesztő / architekt**: `adrmap new` paranccsal ADR-t hoz létre (interaktívan vagy flagekkel), státuszt vált, supersede-el.
- **Olvasó (csapattag, stakeholder)**: a publikált statikus oldalon keres és szűr ADR-ek között.
- **Workshop-résztvevő**: az ajánlott eszközként telepíti és kipróbálja.
- **Log4brains-t használó csapat**: migrációs paranccsal átáll.

## Scope-ban (v1)

- `adrmap init`: projekt felkészítése (config, ADR mappa, első ADR).
- `adrmap new`: flagek nélkül interaktív (rákérdez a mezőkre, majd `$EDITOR`), flagekkel scriptelhető (pl. `adrmap new "Cím" --status proposed ...`).
- Formátum: markdown fájl YAML frontmatterrel (státusz, dátum, tagek, döntéshozók, supersedes stb.).
- Státusz-életciklus és `supersedes` kapcsolatok kezelése dedikált parancsokkal (pl. `adrmap status`, `adrmap supersede`).
- Monorepo támogatás: több csomag ADR-jei egy oldalon (log4brains-szerűen).
- `adrmap preview`: lokális preview szerver élő újratöltéssel.
- `adrmap build`: statikus site build CI-ból / GitHub Pages-re.
- Keresés a weboldalon, szerver nélkül (kliensoldali index): cím, teljes szöveg, fuzzy/elgépelés-tűrő, szűrés metaadatokra (státusz, dátum, tagek, döntéshozók).
- Témázás: saját név, logó a weboldalon.
- Log4brains kompatibilitás migrációval: meglévő log4brains repók (`.log4brains.yml`, MADR-stílusú törzsbeli metaadatok) átalakítása adrmap formátumra (migrációs parancs).

## Scope-on kívül

- Drop-in, változtatás nélküli log4brains-kompatibilitás (saját config és formátum van, migrációval).
- Git history-ból számolt dátumok, szerzők megjelenítése.
- Futó szerver / Docker image belső hostingra (csak lokális preview és statikus build).

## Sikerkritériumok

_(nyitott)_

## Korlátok

- Rust, egyetlen `adrmap` binárisként terjesztve.
- A statikus oldal keresése szerver nélkül működik.
- A repó az `adrmap` GitHub org alatt van.

## Nyitott kérdések és feltételezések

- Sikerkritériumok: mitől lesz sikeres?
- Terjesztés: milyen csatornákon telepíthető (cargo, Homebrew, release binárisok…)?
- Platformok (Linux/macOS/Windows)?
- A weboldal technológiája (JS nélküli? kliensoldali SPA?).
- Licenc: a repóban már van LICENSE (Apache-2.0 méretű) – feltételezés: marad.
