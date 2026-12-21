//! The crib's View Rewards (`tools/research-rewards/VIEW_REWARDS.md` A to
//! C): the reward options, the magazine and DVD galleries and the signed
//! sponsors.
//!
//! **The original's**:
//! - **The reward options** (`UI_CribRewardOptionsMain.fng`, `0x4AFB70`,
//!   handler `0x495B10`): three icon rows, View Magazines, View DVD Covers
//!   and View Signed Sponsors, each locked when its count is 0 (`+0x22`):
//!   the magazines done (types 1 and 3, `0x510D50(1)`), the DVD covers done
//!   (types 2 and 4, `0x510D50(2)`), the stage blocks' sponsors
//!   (`0x5009E0`). Accept on a locked row does nothing, no sound
//!   (`0x495B28`). The first visit since the crib highlights the first row,
//!   later ones the row left (`0x836327`, `0x50B8A0`).
//! - **The galleries** (`UI_MagazineSelect.fng`, mode `0x838578`): one row
//!   per objective done of the mode's types in objective order (`0x523F60`),
//!   the mode's icon on every row, its label the cover's `_TITLE`
//!   (`0x43DB80`); `HEADER_TEXT` the mode's, `CAR_STATS` "View Magazine" or
//!   "View DVD", the title and `_BODY` in the box and `MAGTHUMB` the
//!   cover's masthead (`0x54B150`, `0x54B29A`).
//! - **The view** (`UI_MagazineView.fng`): the memory card's screenshot of
//!   the cover, the file a shoot's Yes saved (`cover_photo`); none, or one
//!   refused, is the original's failed load, back to the gallery
//!   (`0x2B46FE08`).
//! - **The signed sponsors** (`UI_RewardsSponsor.fng`, `0x4AFD00`,
//!   `0x495D30`): one row per stage from 0 to the career's with a sponsor,
//!   its logo the row's icon; the page the contract's writes with the
//!   **current** stage's U.R.L. cash for every sponsor (`0x500A40(0x862838)`);
//!   accepting does nothing (`0x50C2F0`).

use crate::career_shoots::Shoot;

pub const OPTIONS: &str = "UI_CribRewardOptionsMain.fng";
pub const GALLERY: &str = "UI_MagazineSelect.fng";
pub const VIEW: &str = "UI_MagazineView.fng";
pub const SPONSORS: &str = "UI_RewardsSponsor.fng";

/// The gallery's objects (`0x54B150`).
pub const HEADER_TEXT: u32 = 0x42AD_B44C;
pub const CAR_STATS: u32 = 0x010C_BA23;
pub const MAG_NAME: u32 = 0x9E30_2291;
pub const MAG_BODY: u32 = 0x3554_DEB1;
pub const MAGTHUMB: u32 = 0xD291_41B4;
/// The sponsors page's large logo (`0x495D49`).
pub const OPTION_MASTER: u32 = 0xB046_69E3;

/// The reward options' rows (`0x4AFB70`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Magazines,
    Dvds,
    Sponsors,
}

impl Row {
    pub const ALL: [Row; 3] = [Row::Magazines, Row::Dvds, Row::Sponsors];

    /// The icon's full name (the pack clips names to 23 characters).
    pub fn icon(self) -> &'static str {
        match self {
            Row::Magazines => "REWARDS_ICON_VIEW_MAGAZINES",
            Row::Dvds => "REWARDS_ICON_VIEW_DVD_COVERS",
            Row::Sponsors => "REWARDS_ICON_VIEW_SPONSORS",
        }
    }

    pub fn icon_hash(self) -> u32 {
        match self {
            Row::Magazines => 0xFF29_3517,
            Row::Dvds => 0x597D_F2A7,
            Row::Sponsors => 0x0878_FFDF,
        }
    }

    /// The label's key, pushed to the icon option (`0x51F670`:
    /// `0x4AFBED`, `0x4AFC48`, `0x4AFCA6`): drawn on `ICON_TITLE` by its
    /// hash, the package's own where a file lacks it.
    pub fn label(self) -> u32 {
        match self {
            Row::Magazines => 0xC799_3F9A,
            Row::Dvds => 0x7647_B08C,
            Row::Sponsors => 0xE000_4602,
        }
    }

    /// The row's vtable and its action.
    pub fn vtable(self) -> (u32, u32) {
        match self {
            Row::Magazines => (0x0079_0E28, 0x004A_FB00),
            Row::Dvds => (0x0079_0E30, 0x004A_FB20),
            Row::Sponsors => (0x0079_0E38, 0x004A_FB40),
        }
    }
}

/// The gallery's mode (`0x838578`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Magazines = 1,
    Dvds = 2,
}

impl Mode {
    /// The objective types it lists.
    pub fn kinds(self) -> [u8; 2] {
        match self {
            Mode::Magazines => [1, 3],
            Mode::Dvds => [2, 4],
        }
    }

    /// `MAGAZINE_SELECT_HEADER` or `DVD_SELECT_HEADER`.
    pub fn header(self) -> u32 {
        match self {
            Mode::Magazines => 0xF733_3312,
            Mode::Dvds => 0x653B_26C4,
        }
    }

    /// "View Magazine" or "View DVD".
    pub fn view_label(self) -> u32 {
        match self {
            Mode::Magazines => 0x2465_36EF,
            Mode::Dvds => 0xBB09_5CA1,
        }
    }

    /// The console help label (`+0x28`); the DVDs' is in no language file.
    pub fn help(self) -> u32 {
        match self {
            Mode::Magazines => 0x82F2_0772,
            Mode::Dvds => 0x8A9E_7F44,
        }
    }

    /// The category's icon on every row.
    pub fn icon(self) -> Row {
        match self {
            Mode::Magazines => Row::Magazines,
            Mode::Dvds => Row::Dvds,
        }
    }
}

/// `0x43DB80`: `bStringHash`'s loop continued from `seed`.
pub fn continue_hash(seed: u32, text: &str) -> u32 {
    text.bytes()
        .fold(seed, |h, b| h.wrapping_mul(33).wrapping_add(u32::from(b)))
}

/// A cover's title key.
pub fn title(cover: u32) -> u32 {
    continue_hash(cover, "_TITLE")
}

/// A cover's body key.
pub fn body(cover: u32) -> u32 {
    continue_hash(cover, "_BODY")
}

/// A gallery row: the objective's index, its hash and its cover key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cover {
    pub index: usize,
    pub hash: u32,
    pub cover: u32,
}

/// `0x523F60`: the objectives done of the mode's types, in their order.
pub fn gallery(shoots: &[Shoot], done: &dyn Fn(u32) -> bool, mode: Mode) -> Vec<Cover> {
    shoots
        .iter()
        .filter(|shoot| mode.kinds().contains(&shoot.kind) && done(shoot.hash))
        .map(|shoot| Cover {
            index: shoot.index,
            hash: shoot.hash,
            cover: shoot.cover,
        })
        .collect()
}

/// `0x510D50`: the gallery's length.
pub fn count(shoots: &[Shoot], done: &dyn Fn(u32) -> bool, mode: Mode) -> usize {
    gallery(shoots, done, mode).len()
}

/// `0x4AFD00`: each stage from 0 to `stage` inclusive with a sponsor, and
/// its hash.
pub fn signed(sponsors: &[u32], stage: i32) -> Vec<(usize, u32)> {
    sponsors
        .iter()
        .copied()
        .enumerate()
        .take(usize::try_from(stage).map_or(0, |stage| stage + 1))
        .filter(|&(_, hash)| hash != 0)
        .collect()
}

/// `0x5009E0`: any of the eight stage blocks with a sponsor.
pub fn any_signed(sponsors: &[u32]) -> bool {
    sponsors.iter().take(8).any(|&hash| hash != 0)
}

/// `0x4AFB70`'s rows and whether each is locked.
pub fn rows(shoots: &[Shoot], done: &dyn Fn(u32) -> bool, sponsors: &[u32]) -> [(Row, bool); 3] {
    [
        (Row::Magazines, count(shoots, done, Mode::Magazines) == 0),
        (Row::Dvds, count(shoots, done, Mode::Dvds) == 0),
        (Row::Sponsors, !any_signed(sponsors)),
    ]
}

/// Every cover key, the 128x32 mastheads `MAGTHUMB` takes, which no package
/// names.
pub fn textures(shoots: &[Shoot]) -> Vec<u32> {
    shoots.iter().map(|shoot| shoot.cover).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn shoots() -> Option<Vec<Shoot>> {
        Some(crate::career_shoots::rows(&std::fs::read(GLOBALB).ok()?))
    }

    /// The galleries by type in objective order; nothing done, empty.
    #[test]
    fn the_galleries_list_their_types() {
        let Some(shoots) = shoots() else {
            return;
        };
        assert_eq!(shoots.len(), 30);
        let all = |_: u32| true;
        let name = |cover: &Cover| shoots[cover.index].name.clone();
        let magazines = gallery(&shoots, &all, Mode::Magazines);
        assert_eq!(magazines.len(), 20);
        assert_eq!(name(&magazines[0]), "STAGE_2_SHOW_1_PICTURE");
        assert_eq!(name(magazines.last().unwrap()), "STAGE_5_SHOW_8_PICTURE");
        let dvds = gallery(&shoots, &all, Mode::Dvds);
        assert_eq!(dvds.len(), 10);
        assert_eq!(name(&dvds[0]), "STAGE_2_DVD_1");
        assert_eq!(name(dvds.last().unwrap()), "STAGE_5_DVD_4");
        let none = |_: u32| false;
        assert!(gallery(&shoots, &none, Mode::Dvds).is_empty());
        assert_eq!(count(&shoots, &all, Mode::Magazines), 20);
        // The locks: nothing; one DVD; a sponsor.
        assert!(rows(&shoots, &none, &[]).iter().all(|&(_, locked)| locked));
        let one = dvds[0].hash;
        let dvd = |hash: u32| hash == one;
        assert_eq!(
            rows(&shoots, &dvd, &[]).map(|(_, locked)| locked),
            [true, false, true]
        );
        assert_eq!(
            rows(&shoots, &none, &[0, 0, 7]).map(|(_, locked)| locked),
            [true, true, false]
        );
        assert_eq!(textures(&shoots).len(), 30);
    }

    /// `0x43DB80` on `MAGAZINE_SETUP_BB` and `STAGE_5_DVD_4`'s cover.
    #[test]
    fn the_titles_continue_the_cover_hash() {
        assert_eq!(title(0x9E10_1F9E), 0x9D90_733F);
        assert_eq!(body(0x9E10_1F9E), 0xAF67_346B);
        assert_eq!(title(0x6296_8B8E), 0xF094_132F);
        assert_eq!(
            Row::ALL.map(|row| crate::feng::feng_hash(row.icon())),
            Row::ALL.map(Row::icon_hash)
        );
    }

    /// The sponsors to the current stage inclusive; the lock over eight
    /// blocks.
    #[test]
    fn the_sponsors_run_to_the_stage() {
        assert_eq!(signed(&[0, 0, 0xA, 0, 0xB], 3), [(2, 0xA)]);
        assert_eq!(signed(&[0, 0, 0xA, 0, 0xB], 4), [(2, 0xA), (4, 0xB)]);
        assert!(!any_signed(&[0; 8]));
        assert!(!any_signed(&[0, 0, 0, 0, 0, 0, 0, 0, 5]));
        assert!(any_signed(&[0, 3]));
    }

    /// The three packages parse with their objects, and every masthead is a
    /// texture in `FrontB.lzc`.
    #[test]
    fn the_packages_hold_their_objects() {
        let (Some(shoots), Ok(raw)) = (shoots(), std::fs::read("../nfsu2/FRONTEND/FrontB.lzc"))
        else {
            return;
        };
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let packages = crate::feng::packages(&bundle);
        let parse = |name: &str| {
            let (_, body) = packages
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .unwrap_or_else(|| panic!("{name}"));
            crate::feng::Package::parse(body)
        };
        let has = |package: &crate::feng::Package, hash: u32| {
            package.objects.iter().any(|object| object.hash == hash)
        };
        let options = parse(OPTIONS);
        assert!(has(&options, crate::feng::feng_hash("OPTION_MASTER")));
        let gallery = parse(GALLERY);
        for hash in [MAGTHUMB, MAG_NAME, MAG_BODY, HEADER_TEXT, CAR_STATS] {
            assert!(has(&gallery, hash), "{hash:08X}");
        }
        let sponsors = parse(SPONSORS);
        for hash in [
            OPTION_MASTER,
            0xF13F_76B4,
            0xF25B_6BBA,
            0x7D8E_1791,
            0x195D_8D22,
            0xF13C_EF3F,
        ] {
            assert!(has(&sponsors, hash), "{hash:08X}");
        }
        let packs = crate::feng::texture_packs(&bundle);
        for cover in super::textures(&shoots) {
            assert!(
                crate::feng::pack_texture(&packs, cover).is_some(),
                "{cover:08X}"
            );
        }
        for row in [Row::Magazines, Row::Dvds] {
            assert_eq!(
                crate::feng::texture_hash_named(&packs, row.icon()),
                Some(row.icon_hash())
            );
        }
    }
}
