# multyemu

Emulatore multi-piattaforma in Rust: un core con architettura a moduli
(trait comuni per CPU, memoria, video, audio e input) e un front-end
nativo per desktop, a cui si agganciano i moduli delle console.

## Struttura

- `crates/emu-core` — trait e tipi condivisi (framebuffer, input, interfaccia `Emulator`)
- `crates/emu-nes` — primo modulo console: Nintendo Entertainment System (mapper NROM)
- `crates/emu-frontend` — app nativa (winit + pixels) per Windows, macOS e Linux

## Aggiungere una nuova console

Ogni console è una crate separata che implementa il trait `emu_core::Emulator`
(`load_rom`, `reset`, `run_frame`, `frame`, `set_input`, `audio_samples`).
Il front-end la collega senza conoscere i dettagli interni: per aggiungere un
sistema basta creare `crates/emu-<sistema>`, implementare il trait e
registralo nel front-end.

## Compilare

```bash
cargo build --release
```

## Usare

```bash
cargo run --release -p emu-frontend -- /percorso/rom.nes
```

## Tabella di compatibilità prevista

| Console | Stato |
|---|---|
| NES (NROM) | in sviluppo |
| Game Boy | pianificata |
| CHIP-8 | pianificata |
