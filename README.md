# multyemu

Emulatore multi-piattaforma in Rust: un core con architettura a moduli
(trait comuni per CPU, memoria, video, audio e input) e un front-end
nativo per desktop, a cui si agganciano i moduli delle console.

## Struttura

- `crates/emu-core` — trait e tipi condivisi (framebuffer, input, interfaccia `Emulator`)
- `crates/emu-nes` — primo modulo console: Nintendo Entertainment System (mapper NROM)
- `crates/emu-frontend` — app nativa (winit + pixels) per Windows, macOS e Linux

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
