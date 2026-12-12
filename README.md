# multyemu

Emulatore multi-piattaforma in Rust: un core con architettura a moduli
(trait comuni per CPU, memoria, video, audio e input) e un front-end
nativo per desktop, a cui si agganciano i moduli delle console.

## Struttura

- `crates/emu-core` — trait e tipi condivisi (framebuffer, input, interfaccia `Emulator`)
- `crates/emu-nes` — Nintendo Entertainment System (mapper NROM)
- `crates/emu-gba` — Game Boy Advance (base: header, memoria, avvio ARM7TDMI)
- `crates/emu-snes` — Super Nintendo (segnaposto: rilevamento LoROM/HiROM)
- `crates/emu-md` — Mega Drive / Genesis (segnaposto: header SEGA + vettori 68000)
- `crates/emu-dc` — Dreamcast (segnaposto: header IP.BIN + registro SH-4)
- `crates/emu-frontend` — app nativa (winit + pixels) per Windows, macOS e Linux

I target (console e livelli di fedeltà) sono in [`docs/TARGETS.md`](docs/TARGETS.md);
il piano di sviluppo console per console è in [`docs/ROADMAP.md`](docs/ROADMAP.md);
la visione a lungo range (salva stati, TAS, netplay...) è in
[`docs/AMBITIONS.md`](docs/AMBITIONS.md).

## Aggiungere una nuova console

Ogni console è una crate separata che implementa il trait `emu_core::Emulator`
(`load_rom`, `reset`, `run_frame`, `frame`, `set_input`, `audio_samples`).
Il front-end la collega senza conoscere i dettagli interni: per aggiungere un
sistema basta creare `crates/emu-<sistema>`, implementare il trait e
registralo nel front-end. La guida passo-passo con l'ordine degli strati
consigliato è in `docs/ROADMAP.md`.

## Compilare

```bash
cargo build --release
```

## Usare

Il modulo console viene scelto dall'estensione del file:

```bash
cargo run --release -p emu-frontend -- /percorso/rom.nes   # NES
cargo run --release -p emu-frontend -- /percorso/rom.gba   # GBA (solo avvio)
cargo run --release -p emu-frontend -- /percorso/rom.sfc   # SNES (segnaposto)
cargo run --release -p emu-frontend -- /percorso/rom.md    # Mega Drive (segnaposto)
cargo run --release -p emu-frontend -- /percorso/rom.gdi   # Dreamcast (segnaposto)
```

## Tabella di compatibilità

| Console | Stato |
|---|---|
| NES (NROM) | base completa, in sviluppo attivo |
| GBA | base: header + memoria + CPU avviata |
| SNES | segnaposto strutturato |
| Mega Drive | segnaposto strutturato |
| Dreamcast | segnaposto strutturato (preferita del fondatore 😄) |
| CHIP-8, Game Boy, Atari 2600 | in roadmap |
