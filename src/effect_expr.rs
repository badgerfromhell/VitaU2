//! The compiled effects' parameter bindings (N7 of
//! `tools/research-next/NEXT.md`, the packet `n7_effect_bindings_spec.json`):
//! the 87 `FXLC` expressions of the `WORLD`, `WORLDREFLECT`,
//! `WORLDHEADLIGHTREFLECT`, `FE` and `SKYMORPH` effects, and the texture
//! filters the native code sets from the graphics option.
//!
//! **Expressions**: each state or sampler setting an effect binds to a
//! parameter is a D3DX preshader of the `FXLC` block: every one in the five
//! effects is a sequence of `MOV`s, `n` consecutive numbers (1 to 4) from a
//! source table at an offset to a destination table at an offset (table 1 the
//! immediates, table 2 the parameters' registers, table 4 the render and
//! sampler state's own). There is no other opcode, no indirection and no
//! unread byte (`n7_effect_bindings.py`); the `CTAB` names the parameters and
//! the targets are the effect's own states (`MaxAnisotropy`, `MinFilter`,
//! `MagFilter`, `AddressU`, `FogColor`, ...).
//!
//! **Filters** (`0x5D105E`..`0x5D10CA` binds `BaseMinTextureFilter` at
//! `+0x9C`, `BaseMagTextureFilter` at `+0xC4`, `BaseTextureFilterParam` at
//! `+0xEC`; the minification is set at `0x5D2086`..`0x5D20D0`, the
//! magnification at `0x5BE560`, the anisotropy from the device's maximum at
//! `0x5D2123`): the option 0 is point (1), 1 linear (2), 2 anisotropic (3)
//! except on the vendor `0x102B`, which takes linear; the magnification of 2
//! is `((TextureFilterCaps & 0x04000000) | 0x08000000) >> 26`, linear or
//! anisotropic by the device's caps.
//!
//! The Vita has neither a D3D effect system nor an anisotropic filter; this
//! is the original's rule held as it is, for the sampler states a port reads
//! out of the effects (`WORLD` and `SKYMORPH` both wrap and mip linearly).

use std::collections::BTreeMap;

/// One `MOV`: `components` numbers from `input` to `output`, each a table and
/// an offset in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mov {
    pub components: usize,
    pub input: (u32, usize),
    pub output: (u32, usize),
}

/// The registers' tables: an unwritten slot is `None`.
pub type Tables = BTreeMap<u32, Vec<Option<f64>>>;

/// Runs an expression over the tables it reads (they are not changed) and
/// returns the tables it wrote: each of those the program wrote at least once,
/// sized to the highest slot written.
pub fn evaluate(expression: &[Mov], inputs: &Tables) -> Tables {
    let mut tables = inputs.clone();
    for mov in expression {
        let source = tables
            .get(&mov.input.0)
            .and_then(|table| table.get(mov.input.1..mov.input.1 + mov.components))
            .map(<[Option<f64>]>::to_vec)
            .unwrap_or_else(|| vec![None; mov.components]);
        let destination = tables.entry(mov.output.0).or_default();
        let end = mov.output.1 + mov.components;
        if destination.len() < end {
            destination.resize(end, None);
        }
        destination[mov.output.1..end].copy_from_slice(&source);
    }
    tables
        .into_iter()
        .filter(|(table, _)| !inputs.contains_key(table))
        .collect()
}

/// What the option makes of the three filter bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filters {
    pub min: u32,
    pub mag: u32,
    pub anisotropy: u32,
}

/// `0x5D2086`, `0x5BE560`, `0x5D2123`: the texture filter option (0 to 2),
/// the device's vendor, its `TextureFilterCaps` and maximum anisotropy.
pub fn filters(option: u32, vendor: u32, caps: u32, max_anisotropy: u32) -> Option<Filters> {
    let matrox = vendor == 0x102B;
    let (min, mag) = match option {
        0 => (1, 1),
        1 => (2, 2),
        2 if matrox => (2, 2),
        2 => (3, ((caps & 0x0400_0000) | 0x0800_0000) >> 26),
        _ => return None,
    };
    Some(Filters {
        min,
        mag,
        anisotropy: max_anisotropy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_outside_the_three_has_no_filter() {
        assert_eq!(filters(3, 0, 0, 16), None);
        assert_eq!(
            filters(2, 0x102B, 0x0400_0000, 16),
            Some(Filters {
                min: 2,
                mag: 2,
                anisotropy: 16
            })
        );
    }
}
