# Ambizioni di multyemu

Questo documento è la **visione a lungo range**: cosa sarebbe bello raggiungere
un giorno. Non è un piano di lavoro e non implica ordine o tempi — ogni voce
qui elencata è deliberatamente *fuori* dalla roadmap operativa
([`ROADMAP.md`](ROADMAP.md)), che invece procede a piccoli strati.

L'ispirazione è BizHawk: un emulatore multi-console dove tutto è coerente,
con gli stessi strumenti su ogni sistema. La differenza voluta: multyemu è
scritto in Rust, con un'architettura a crate indipendenti e un codice
pensato per essere letto e continuato.

## Le ambizioni

### Emulazione
- [ ] Tutte le console della fondazione giocabili (NES, GBA, SNES, Mega Drive)
- [ ] Aggiungere le console "facili" della roadmap: CHIP-8, Game Boy, Atari 2600,
      Master System / Game Gear
- [ ] Salva stati universali: un solo formato per tutte le console,
      serializzabile e versionato
- [ ] Rewind (torna indietro nel tempo in tempo reale)
- [ ] Fast-forward e slow-motion con audio corretto
- [ ] Supporto BIOS opzionale dove serve (GBA, SMS, ecc.)

### TAS e strumenti
- [ ] Registrazione input e riproduzione (rerecording, come i `.bk2` di BizHawk)
- [ ] Movie: file di replay condivisibili, indipendenti dalla console
- [ ] Frame advance (avanza di un frame con un tasto)
- [ ] Ram watch / ram search (visualizzare e cercare valori in memoria)
- [ ] Lua scripting per bot e strumenti (come in BizHawk) — o una alternativa
      moderna integrata in Rust
- [ ] Screenshot e registrazione video/audio

### Esperienza utente
- [ ] Un launcher unico: libreria di ROM con cover art, per console
- [ ] Binding tastiera/gamepad rimappabili e salvati
- [ ] Controller multipli (più giocatori)
- [ ] Shader post-processing (CRT, upscaling, filtri)
- [ ] Pausing, resume istantaneo, avvio automatico dall'ultimo stato

### Architettura
- [ ] Front-end WASM: l'emulatore gira anche nel browser (il core Rust lo
      permette già per costruzione)
- [ ] Sync del salva stato tra dispositivi (file locale o cloud, scelta dell'utente)
- [ ] Hot-plug: aggiungere un modulo console senza toccare il front-end
      (già vero per costruzione — mantenerlo)
- [ ] Benchmark per-console: ogni modulo dichiara i FPS raggiunti sull'host

### Community (lontano, ma nel sogno)
- [ ] Netplay (giocare in rete su console locali)
- [ ] Pubblicazione binari per Windows/macOS/Linux dalla CI

## Regole che non cambiano

1. **Strati piccoli e testati**: mai un modulo grande e monolitico.
2. **Il core non sa nulla del front-end**: ogni console è una crate che
   implementa `emu_core::Emulator`.
3. **Chi abbandona deve poter riprendere**: ogni modulo fermo dice esattamente
   dove si è fermato (`Step::Unimplemented`), la roadmap elenca il prossimo
   strato, i test sono sempre verdi.
4. **Le ambizioni non giustificano fretta**: una console giocabile e solida
   vale più di dieci segnaposto.
