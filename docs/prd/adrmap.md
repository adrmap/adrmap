# PRD: adrmap – Rust alapú log4brains alternatíva

## Cél

Egy aktívan karbantartott, Rust-ban írt CLI (`adrmap`), amivel Architecture Decision Recordokat (ADR) lehet létrehozni és kezelni, lokálisan élő preview-ban böngészni, és kereshető statikus weboldalként publikálni. A projekt az `adrmap` GitHub org alatt él, így ha elterjed, a jogosultságok és az ownership kézben tarthatók.

## Probléma

- A log4brains gyakorlatilag abandoned, a függőségei elavultak; a forkok sem fejlődnek érdemben, és az ownershipet nem lehetett átvenni.
- Workshopokon kell egy ajánlható ADR tooling; korábban a log4brains volt az, de egy elhagyott projektet nehéz ajánlani.
- Hiányzó funkciók, pl. jobb (elgépelés-tűrő) keresés és metaadat-szűrés.
- Cél egy saját, Rust-os eszköz, ami nem kerül megint ugyanebbe a helyzetbe.

## Felhasználók és útvonalak

- **Workshop-résztvevő**: telepíti (`npx adrmap` vagy release bináris), `adrmap init`, első ADR, `adrmap preview` – néhány perc alatt.
- **Fejlesztő / architekt**: `adrmap new`-val ADR-t hoz létre (interaktívan vagy flagekkel), státuszt vált, supersede-el; lokálisan preview-zza.
- **CI / platform csapat**: `adrmap build` a pipeline-ban, statikus oldal GitHub Pages-re; hibás ADR esetén a build elbukik.
- **Olvasó (csapattag, stakeholder)**: a publikált oldalon idővonal/lista nézetben böngész, keres és szűr.
- **Log4brains-t használó csapat**: `adrmap migrate` (előbb dry-run), majd átáll.

## Scope-ban (v1)

### CLI
- `adrmap init`: projekt felkészítése (config, ADR mappa, első ADR).
- `adrmap new`: flagek nélkül interaktív (rákérdez a mezőkre, majd `$EDITOR`), flagekkel scriptelhető (pl. `adrmap new "Cím" --status proposed --tags db`).
- Státusz-életciklus és `supersedes` kapcsolatok dedikált parancsokkal (pl. `adrmap status`, `adrmap supersede`).
- `adrmap preview`: lokális preview szerver élő újratöltéssel.
- `adrmap build`: statikus site build CI-ból / GitHub Pages-re.
- `adrmap migrate`: log4brains repó átalakítása helyben (törzsbeli MADR-metaadat → YAML frontmatter, `.log4brains.yml` → adrmap config), `--dry-run` opcióval.

### ADR formátum
- Markdown fájl YAML frontmatterrel (státusz, dátum, tagek, döntéshozók, supersedes stb.).
- Fájlnév: dátum + slug, mint a log4brains (pl. `20261201-use-postgres.md`) – kevesebb merge konfliktus párhuzamos ágakon.
- Fix státuszlista, log4brains-szerűen: draft, proposed, accepted, rejected, deprecated, superseded.
- Több beépített sablon (MADR, Nygard), ezek közül választható, plusz projektenként saját sablon.

### Monorepo
- Több csomag ADR-jei egy oldalon; a csomagok ADR mappáit automatikusan deríti fel a repóban (pl. minden `docs/adr` mappa).

### Weboldal
- log4brains-szerű felépítés: bal oldali idővonal/lista, ADR nézet, keresőmező, kliensoldali navigáció.
- Keresés szerver nélkül (kliensoldali index): cím, teljes szöveg, fuzzy / elgépelés-tűrő, szűrés metaadatokra (státusz, dátum, tagek, döntéshozók).
- Markdown extrák: kód syntax highlight, Mermaid diagramok, képek/csatolmányok az ADR mappából.
- Sötét mód.
- Témázás: saját név, logó.

### Hibakezelés
- Hibás ADR (rossz/hiányzó frontmatter, nem létező supersedes hivatkozás, ismeretlen státusz): `build` hibával áll le (CI-ban elkapható); `preview` figyelmeztet, de fut tovább.

### Terjesztés
- Előre fordított binárisok GitHub Release-ből + install script.
- npm wrapper (`npx adrmap`), hogy log4brains-felhasználóknak ismerős legyen.
- Platformok: Linux x86_64, macOS (Intel + Apple Silicon), Windows x86_64.

## Scope-on kívül

- Drop-in, változtatás nélküli log4brains-kompatibilitás (saját config és formátum, migrációval).
- Git history-ból számolt dátumok, szerzők.
- Futó szerver / Docker image belső hostingra.
- Konfigurálható státuszlista.
- Dedikált ADR-ek közötti hivatkozás-szintaxis (a `supersedes` kapcsolaton túl); sima markdown linkek persze működnek.
- Lokalizáció: a CLI, a weboldal és a sablonok csak angolul.
- v1-ben: crates.io, Homebrew, Docker image terjesztés; Linux arm64.

## Sikerkritériumok

1. Workshopon telepítés + `init` + első ADR + `preview` ≤ 5 perc.
2. Meglévő log4brains projekt(ek) sikeresen migrálva `adrmap migrate`-tel.
3. Gyorsabb és könnyebb, mint a log4brains: 100 ADR-es projekt buildje ≤ 1 mp, bináris ≤ 20 MB.
4. Külső adoptáció (csillagok, issue-k, contributorok) – nincs számszerű cél, a trendet figyeljük.

## Korlátok

- Rust, egyetlen `adrmap` binárisként (a webes assetek beágyazva).
- A statikus oldal keresése szerver nélkül működik.
- A repó az `adrmap` GitHub org alatt van; licenc: Apache-2.0 (a repóban már ez van).

## Nyitott kérdések és feltételezések

- Feltételezés: a config fájl a repó gyökerében van (pl. `adrmap.toml`); pontos név/formátum implementációs döntés.
- Feltételezés: a monorepo-felderítés alapmintája `**/docs/adr`, és a `.gitignore`-ban lévő mappákat (pl. `node_modules`) kihagyja.
- Feltételezés: az npm wrapper a GitHub Release binárisát tölti le / platform-csomagokból választ – implementációs döntés.
