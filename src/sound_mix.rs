//! The mix maps' kernels the world's sounds go through (research note O3,
//! `tools/research-open/OPEN.md` W1 and W2): a source's level by its
//! distance and side from the listener, a master's level in millibels, and
//! the gain that level gives.
//!
//! - **The spatial level** (`0x468580`, `0x468380`): the source's angle
//!   round the listener picks a quadrant `q = angle >> 14` and the next one;
//!   each has a shape and a near and far distance. Past both far ends the
//!   level is -10,000 (silence); otherwise the distance, clamped to each
//!   quadrant's range, is a point `p` from 0 (near) to 32,767 (far), each
//!   point's curve is taken with the **current** quadrant's shape, and the
//!   two are blended by how far round the quadrant the source is, then
//!   turned into millibels by the log table (`0x468050`).
//! - **The master** (`0x467460`, `0x477AA0`): `-k` plus its inputs, held to
//!   `[-k - 10,000, k]`, plus the output's offset and the spatial level;
//!   under -10,000 it is silent, over 0 full, else `0x467FF0`'s gain.
//! - **The gain** (`0x467FF0`): `table[-(level % 602)] >> -(level / 602)`,
//!   none under 50: 602 millibels a halving.
//!
//! The three tables are the executable's (`0x7EE7F0`, `0x7EF7F8`,
//! `0x7EE7EC` read downward), read out of `SPEED2.EXE` offline and committed.
//! Ours: the angle by
//! `acos` where the original has a 208-entry table (`0x43C490`).

/// `0x7EE7F0`: millibels over a power of two, by the amplitude's next
/// five bits.
pub const LOG: [i32; 512] = [
    0, 1, 3, 5, 6, 8, 10, 11, 13, 15, 16, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 34, 36, 38, 39,
    41, 42, 44, 46, 47, 49, 50, 52, 54, 55, 57, 58, 60, 62, 63, 65, 66, 68, 69, 71, 73, 74, 76, 77,
    79, 80, 82, 83, 85, 87, 88, 90, 91, 93, 94, 96, 97, 99, 100, 102, 103, 105, 106, 108, 109, 111,
    112, 114, 115, 117, 118, 120, 121, 123, 124, 126, 127, 128, 130, 131, 133, 134, 136, 137, 139,
    140, 142, 143, 144, 146, 147, 149, 150, 152, 153, 154, 156, 157, 159, 160, 161, 163, 164, 166,
    167, 168, 170, 171, 173, 174, 175, 177, 178, 180, 181, 182, 184, 185, 186, 188, 189, 191, 192,
    193, 195, 196, 197, 199, 200, 201, 203, 204, 205, 207, 208, 209, 211, 212, 213, 215, 216, 217,
    219, 220, 221, 223, 224, 225, 227, 228, 229, 230, 232, 233, 234, 236, 237, 238, 240, 241, 242,
    243, 245, 246, 247, 248, 250, 251, 252, 254, 255, 256, 257, 259, 260, 261, 262, 264, 265, 266,
    267, 269, 270, 271, 272, 274, 275, 276, 277, 279, 280, 281, 282, 283, 285, 286, 287, 288, 290,
    291, 292, 293, 294, 296, 297, 298, 299, 300, 302, 303, 304, 305, 306, 308, 309, 310, 311, 312,
    313, 315, 316, 317, 318, 319, 321, 322, 323, 324, 325, 326, 328, 329, 330, 331, 332, 333, 334,
    336, 337, 338, 339, 340, 341, 343, 344, 345, 346, 347, 348, 349, 350, 352, 353, 354, 355, 356,
    357, 358, 360, 361, 362, 363, 364, 365, 366, 367, 368, 370, 371, 372, 373, 374, 375, 376, 377,
    378, 379, 381, 382, 383, 384, 385, 386, 387, 388, 389, 390, 391, 392, 394, 395, 396, 397, 398,
    399, 400, 401, 402, 403, 404, 405, 406, 407, 409, 410, 411, 412, 413, 414, 415, 416, 417, 418,
    419, 420, 421, 422, 423, 424, 425, 426, 427, 428, 429, 430, 432, 433, 434, 435, 436, 437, 438,
    439, 440, 441, 442, 443, 444, 445, 446, 447, 448, 449, 450, 451, 452, 453, 454, 455, 456, 457,
    458, 459, 460, 461, 462, 463, 464, 465, 466, 467, 468, 469, 470, 471, 472, 473, 474, 475, 476,
    477, 478, 479, 480, 481, 482, 483, 484, 485, 486, 486, 487, 488, 489, 490, 491, 492, 493, 494,
    495, 496, 497, 498, 499, 500, 501, 502, 503, 504, 505, 506, 507, 508, 508, 509, 510, 511, 512,
    513, 514, 515, 516, 517, 518, 519, 520, 521, 522, 523, 523, 524, 525, 526, 527, 528, 529, 530,
    531, 532, 533, 534, 535, 535, 536, 537, 538, 539, 540, 541, 542, 543, 544, 545, 545, 546, 547,
    548, 549, 550, 551, 552, 553, 554, 554, 555, 556, 557, 558, 559, 560, 561, 562, 562, 563, 564,
    565, 566, 567, 568, 569, 570, 570, 571, 572, 573, 574, 575, 576, 577, 577, 578, 579, 580, 581,
    582, 583, 584, 584, 585, 586, 587, 588, 589, 590, 590, 591, 592, 593, 594, 595, 596, 596, 597,
    598, 599, 600, 601,
];

/// `0x7EF7F8`: shape 4's curve, 32,767 near falling to 0 far, read from
/// its end.
pub const SHAPE4: [i32; 513] = [
    32767, 32766, 32766, 32765, 32764, 32763, 32761, 32759, 32757, 32754, 32751, 32748, 32744,
    32740, 32736, 32732, 32727, 32722, 32716, 32711, 32705, 32698, 32692, 32685, 32677, 32670,
    32662, 32654, 32645, 32636, 32627, 32618, 32608, 32598, 32588, 32577, 32566, 32555, 32543,
    32531, 32519, 32507, 32494, 32481, 32467, 32454, 32439, 32425, 32410, 32395, 32380, 32365,
    32349, 32333, 32316, 32299, 32282, 32265, 32247, 32229, 32211, 32192, 32173, 32154, 32134,
    32115, 32094, 32074, 32053, 32032, 32011, 31989, 31967, 31945, 31922, 31900, 31876, 31853,
    31829, 31805, 31781, 31756, 31731, 31706, 31680, 31654, 31628, 31602, 31575, 31548, 31521,
    31493, 31465, 31437, 31408, 31379, 31350, 31321, 31291, 31261, 31231, 31200, 31169, 31138,
    31106, 31074, 31042, 31010, 30977, 30944, 30911, 30877, 30844, 30810, 30775, 30740, 30705,
    30670, 30634, 30599, 30562, 30526, 30489, 30452, 30415, 30377, 30339, 30301, 30263, 30224,
    30185, 30145, 30106, 30066, 30026, 29985, 29945, 29904, 29862, 29821, 29779, 29737, 29694,
    29651, 29608, 29565, 29522, 29478, 29434, 29389, 29345, 29300, 29254, 29209, 29163, 29117,
    29071, 29024, 28977, 28930, 28883, 28835, 28787, 28739, 28690, 28641, 28592, 28543, 28493,
    28443, 28393, 28343, 28292, 28241, 28190, 28139, 28087, 28035, 27983, 27930, 27877, 27824,
    27771, 27717, 27663, 27609, 27555, 27500, 27445, 27390, 27335, 27279, 27223, 27167, 27111,
    27054, 26997, 26940, 26882, 26825, 26767, 26708, 26650, 26591, 26532, 26473, 26414, 26354,
    26294, 26234, 26173, 26112, 26051, 25990, 25929, 25867, 25805, 25743, 25680, 25618, 25555,
    25492, 25428, 25365, 25301, 25237, 25172, 25108, 25043, 24978, 24912, 24847, 24781, 24715,
    24649, 24582, 24516, 24449, 24382, 24314, 24247, 24179, 24111, 24042, 23974, 23905, 23836,
    23767, 23697, 23628, 23558, 23488, 23417, 23347, 23276, 23205, 23134, 23062, 22991, 22919,
    22847, 22774, 22702, 22629, 22556, 22483, 22409, 22336, 22262, 22188, 22114, 22039, 21965,
    21890, 21815, 21740, 21664, 21589, 21513, 21437, 21360, 21284, 21207, 21130, 21053, 20976,
    20898, 20821, 20743, 20665, 20587, 20508, 20429, 20351, 20272, 20192, 20113, 20033, 19953,
    19873, 19793, 19713, 19632, 19552, 19471, 19390, 19308, 19227, 19145, 19063, 18981, 18899,
    18817, 18734, 18652, 18569, 18486, 18402, 18319, 18235, 18151, 18068, 17983, 17899, 17815,
    17730, 17645, 17560, 17475, 17390, 17304, 17219, 17133, 17047, 16961, 16875, 16788, 16702,
    16615, 16528, 16441, 16354, 16267, 16179, 16091, 16004, 15916, 15827, 15739, 15651, 15562,
    15474, 15385, 15296, 15206, 15117, 15028, 14938, 14848, 14759, 14669, 14578, 14488, 14398,
    14307, 14217, 14126, 14035, 13944, 13853, 13761, 13670, 13578, 13486, 13394, 13302, 13210,
    13118, 13026, 12933, 12841, 12748, 12655, 12562, 12469, 12376, 12283, 12189, 12096, 12002,
    11908, 11814, 11720, 11626, 11532, 11438, 11343, 11249, 11154, 11059, 10964, 10869, 10774,
    10679, 10584, 10488, 10393, 10297, 10202, 10106, 10010, 9914, 9818, 9722, 9626, 9529, 9433,
    9336, 9240, 9143, 9046, 8950, 8853, 8756, 8658, 8561, 8464, 8367, 8269, 8172, 8074, 7976, 7879,
    7781, 7683, 7585, 7487, 7389, 7291, 7193, 7094, 6996, 6898, 6799, 6700, 6602, 6503, 6404, 6306,
    6207, 6108, 6009, 5910, 5811, 5711, 5612, 5513, 5414, 5314, 5215, 5115, 5016, 4916, 4817, 4717,
    4617, 4518, 4418, 4318, 4218, 4118, 4018, 3918, 3818, 3718, 3618, 3518, 3418, 3318, 3217, 3117,
    3017, 2917, 2816, 2716, 2616, 2515, 2415, 2314, 2214, 2113, 2013, 1912, 1812, 1711, 1610, 1510,
    1409, 1309, 1208, 1107, 1007, 906, 805, 705, 604, 503, 402, 302, 201, 100, 0, 0,
];

/// `0x7EE7EC - 4 n`: the gain of `-n` millibels within a halving.
pub const GAIN: [i32; 602] = [
    32730, 32692, 32655, 32617, 32579, 32542, 32504, 32467, 32430, 32392, 32355, 32318, 32281,
    32244, 32206, 32169, 32132, 32095, 32058, 32022, 31985, 31948, 31911, 31874, 31838, 31801,
    31765, 31728, 31692, 31655, 31619, 31582, 31546, 31510, 31473, 31437, 31401, 31365, 31329,
    31293, 31257, 31221, 31185, 31149, 31113, 31077, 31042, 31006, 30970, 30934, 30899, 30863,
    30828, 30792, 30757, 30722, 30686, 30651, 30616, 30580, 30545, 30510, 30475, 30440, 30405,
    30370, 30335, 30300, 30265, 30230, 30196, 30161, 30126, 30091, 30057, 30022, 29988, 29953,
    29919, 29884, 29850, 29816, 29781, 29747, 29713, 29679, 29644, 29610, 29576, 29542, 29508,
    29474, 29440, 29406, 29373, 29339, 29305, 29271, 29238, 29204, 29170, 29137, 29103, 29070,
    29036, 29003, 28970, 28936, 28903, 28870, 28836, 28803, 28770, 28737, 28704, 28671, 28638,
    28605, 28572, 28539, 28506, 28474, 28441, 28408, 28375, 28343, 28310, 28278, 28245, 28213,
    28180, 28148, 28115, 28083, 28051, 28018, 27986, 27954, 27922, 27890, 27858, 27825, 27793,
    27761, 27730, 27698, 27666, 27634, 27602, 27570, 27539, 27507, 27475, 27444, 27412, 27381,
    27349, 27318, 27286, 27255, 27223, 27192, 27161, 27130, 27098, 27067, 27036, 27005, 26974,
    26943, 26912, 26881, 26850, 26819, 26788, 26757, 26726, 26696, 26665, 26634, 26604, 26573,
    26542, 26512, 26481, 26451, 26421, 26390, 26360, 26329, 26299, 26269, 26239, 26208, 26178,
    26148, 26118, 26088, 26058, 26028, 25998, 25968, 25938, 25908, 25879, 25849, 25819, 25789,
    25760, 25730, 25700, 25671, 25641, 25612, 25582, 25553, 25524, 25494, 25465, 25436, 25406,
    25377, 25348, 25319, 25290, 25260, 25231, 25202, 25173, 25144, 25115, 25087, 25058, 25029,
    25000, 24971, 24943, 24914, 24885, 24857, 24828, 24799, 24771, 24742, 24714, 24685, 24657,
    24629, 24600, 24572, 24544, 24516, 24487, 24459, 24431, 24403, 24375, 24347, 24319, 24291,
    24263, 24235, 24207, 24179, 24151, 24124, 24096, 24068, 24040, 24013, 23985, 23957, 23930,
    23902, 23875, 23847, 23820, 23793, 23765, 23738, 23711, 23683, 23656, 23629, 23602, 23574,
    23547, 23520, 23493, 23466, 23439, 23412, 23385, 23358, 23331, 23305, 23278, 23251, 23224,
    23197, 23171, 23144, 23117, 23091, 23064, 23038, 23011, 22985, 22958, 22932, 22906, 22879,
    22853, 22827, 22800, 22774, 22748, 22722, 22696, 22669, 22643, 22617, 22591, 22565, 22539,
    22513, 22487, 22462, 22436, 22410, 22384, 22358, 22333, 22307, 22281, 22256, 22230, 22204,
    22179, 22153, 22128, 22102, 22077, 22052, 22026, 22001, 21976, 21950, 21925, 21900, 21875,
    21849, 21824, 21799, 21774, 21749, 21724, 21699, 21674, 21649, 21624, 21599, 21574, 21550,
    21525, 21500, 21475, 21451, 21426, 21401, 21377, 21352, 21327, 21303, 21278, 21254, 21229,
    21205, 21181, 21156, 21132, 21108, 21083, 21059, 21035, 21011, 20986, 20962, 20938, 20914,
    20890, 20866, 20842, 20818, 20794, 20770, 20746, 20722, 20699, 20675, 20651, 20627, 20603,
    20580, 20556, 20532, 20509, 20485, 20462, 20438, 20415, 20391, 20368, 20344, 20321, 20297,
    20274, 20251, 20227, 20204, 20181, 20158, 20134, 20111, 20088, 20065, 20042, 20019, 19996,
    19973, 19950, 19927, 19904, 19881, 19858, 19835, 19812, 19790, 19767, 19744, 19721, 19699,
    19676, 19653, 19631, 19608, 19586, 19563, 19541, 19518, 19496, 19473, 19451, 19428, 19406,
    19384, 19361, 19339, 19317, 19295, 19273, 19250, 19228, 19206, 19184, 19162, 19140, 19118,
    19096, 19074, 19052, 19030, 19008, 18986, 18964, 18943, 18921, 18899, 18877, 18856, 18834,
    18812, 18791, 18769, 18747, 18726, 18704, 18683, 18661, 18640, 18618, 18597, 18575, 18554,
    18533, 18511, 18490, 18469, 18448, 18426, 18405, 18384, 18363, 18342, 18321, 18299, 18278,
    18257, 18236, 18215, 18194, 18173, 18153, 18132, 18111, 18090, 18069, 18048, 18028, 18007,
    17986, 17965, 17945, 17924, 17903, 17883, 17862, 17842, 17821, 17801, 17780, 17760, 17739,
    17719, 17699, 17678, 17658, 17638, 17617, 17597, 17577, 17556, 17536, 17516, 17496, 17476,
    17456, 17436, 17416, 17396, 17376, 17356, 17336, 17316, 17296, 17276, 17256, 17236, 17216,
    17196, 17177, 17157, 17137, 17117, 17098, 17078, 17058, 17039, 17019, 17000, 16980, 16960,
    16941, 16921, 16902, 16883, 16863, 16844, 16824, 16805, 16786, 16766, 16747, 16728, 16708,
    16689, 16670, 16651, 16632, 16613, 16593, 16574, 16555, 16536, 16517, 16498, 16479, 16460,
    16441, 16422, 16404, 16384,
];

/// The fountains (W1, `0x476F00`): 38 rows of x, y, z and a kind, kind 0
/// the seven at `0x7F0D70`, kind 1 the 31 at `0x7F0B80` (both's fourth word
/// 0), compiled into the executable for track 4000.
pub const FOUNTAINS: [([f32; 3], u8); 38] = [
    ([-154.0, -615.0, 16.0], 0),
    ([-337.0, -702.0, 19.0], 0),
    ([-457.0, -1518.0, 13.0], 0),
    ([-133.0, -1388.0, 15.0], 0),
    ([-2662.0, 2237.0, 229.0], 0),
    ([-1641.0, 532.0, 8.0], 0),
    ([-883.0, 806.0, 40.0], 0),
    ([-106.6500015258789, -575.5800170898438, 17.5], 1),
    (
        [-113.41699981689453, -571.3599853515625, 18.899999618530273],
        1,
    ),
    (
        [-97.80000305175781, -571.6599731445312, 18.860000610351562],
        1,
    ),
    ([102.5199966430664, 581.0, 17.0], 1),
    ([-93.44999694824219, -575.8300170898438, 17.0], 1),
    ([-100.22000122070312, -587.219970703125, 15.5], 1),
    ([-92.0999984741211, -579.9299926757812, 15.5], 1),
    ([137.0, -642.0, 17.0], 1),
    ([-104.0, -653.0, 15.0], 1),
    ([-161.0, -624.0, 16.0], 1),
    ([-343.0, -561.0, 20.0], 1),
    ([-326.0, -55.0, 20.0], 1),
    ([-312.0, -564.0, 20.0], 1),
    ([-309.0, -534.0, 20.0], 1),
    ([-339.0, -530.0, 20.0], 1),
    ([-785.0, -285.0, 23.0], 1),
    ([-432.0, -112.0, 15.0], 1),
    ([-233.0, -283.0, 21.0], 1),
    ([-202.0, -280.0, 21.0], 1),
    ([-571.0, -154.0, 20.0], 1),
    ([-580.0, -163.0, 20.0], 1),
    ([-571.0, -143.0, 19.0], 1),
    ([-564.0, -126.0, 16.0], 1),
    ([-526.0, -27.0, 13.0], 1),
    ([603.0, -177.0, 15.0], 1),
    ([-2134.0, 1687.0, 131.0], 1),
    ([-1500.0, 1143.0, 64.0], 1),
    ([-1214.0, 498.0, 19.0], 1),
    ([-813.0, 725.0, 36.0], 1),
    ([-841.0, 717.0, 36.0], 1),
    ([-123.0, 1499.0, 40.0], 1),
];

/// The level of silence, millibels.
pub const SILENT: i32 = -10_000;

/// A shape's curve at `p`, 0 (near) to 32,767 (far) for the falling ones:
/// shape 0 the table read forward and 2 its square (`0x468160`, `0x468218`,
/// `0x46824B`), 4 the table read from its end and 6 its square (`0x468281`,
/// `0x4682D6`), 5 and 7 those of `32,767 - p` (`0x4681AA`, `0x46817D`), 8 a
/// straight fall, 9 the point itself (`0x4681DA`).
pub fn shape(code: u8, p: i32) -> i32 {
    let p = p.clamp(0, 32_767);
    let square = |s: i32| ((s as i64 * s as i64) as i32) >> 15;
    match code {
        0 => shape0(p),
        2 => square(shape0(p)),
        4 => shape4(p),
        5 => shape4(32_767 - p),
        6 => square(shape4(p)),
        7 => square(shape4(32_767 - p)),
        8 => 32_767 - p,
        9 => p,
        _ => shape4(p),
    }
}

/// `0x468218`: the table read forward from `p >> 6`, none where it is 0.
pub fn shape0(p: i32) -> i32 {
    let p = p.clamp(0, 32_767);
    let index = (p >> 6) as usize;
    let base = SHAPE4[index];
    if base == 0 {
        return 0;
    }
    let next = SHAPE4[index + 1];
    let fraction = ((p & 30) << 9) | 1023;
    base + ((next - base).wrapping_mul(fraction) >> 15)
}

/// A player control with a positive config (`0x477B60`, `0x477BD0`): its
/// private amplitude raised toward full by the config's share, in
/// millibels over the config, at the fallback scale of 32,767.
pub fn control_level(private: i32, config: i32) -> i32 {
    let span = 32_767 - gain_from_level(-config);
    let amplitude = 32_767 - ((i64::from(32_767 - private) * i64::from(span)) >> 15) as i32;
    ((i64::from(log_level(amplitude) + config) * 32_767) >> 15) as i32
}

/// The Physics controller's output 3 (`0x470B19..0x470B52`): the speed's
/// share of 140 mph, 0 to 32,767.
pub fn physics_speed(speed: f32) -> i32 {
    ((f64::from(speed.abs()) * 2.236_999_988_555_908 * 0.007_142_857_182_770_967_5 * 32_767.0)
        as i32)
        .clamp(0, 32_767)
}

/// The speed fader the drive-bys and wooshes share (`0x7F0B40`, its x set
/// to 18 and 45 by `0x77C5B0`; `0x4599E0`): metres a second as 0 to 1.
pub fn speed_fraction(speed: f32) -> f32 {
    ((speed - 18.0) / 27.0).clamp(0.0, 1.0)
}

/// `0x468281`: the table's pair under `p`, interpolated by `p`'s bits 1 to
/// 4.
pub fn shape4(p: i32) -> i32 {
    let p = p.clamp(0, 32_767);
    let index = (511 - (p >> 6)) as usize;
    let base = 32_767 - SHAPE4[index];
    let next = 32_767 - SHAPE4[index + 1];
    let fraction = ((p & 0x1E) << 9) | 1023;
    base + (((next - base).wrapping_mul(fraction)) >> 15)
}

/// `0x468050`: an amplitude, 0 to 32,767, in millibels: -602 a halving
/// below the top bit, the table between.
pub fn log_level(amplitude: i32) -> i32 {
    if amplitude <= 0 {
        return SILENT;
    }
    let Some(k) = (0..16).find(|&k| amplitude & (0x4000 >> k) != 0) else {
        return SILENT;
    };
    let residual = amplitude - (0x4000 >> k);
    let index = if k < 5 {
        residual >> (5 - k)
    } else {
        (residual << (k - 5)) | ((1 << (k - 5)) - 1)
    };
    (-(k + 1) * 602 + LOG[(index as usize).min(511)]).max(SILENT)
}

/// `0x467FF0`: a level in millibels, -10,000 to 0, as a gain of 32,767.
pub fn gain_from_level(level: i32) -> i32 {
    if level >= 0 {
        return 32_767;
    }
    if level <= SILENT {
        return 0;
    }
    let halvings = -(level / 602);
    let within = -(level % 602);
    let gain = GAIN[within as usize] >> halvings.min(31);
    if gain < 50 {
        0
    } else {
        gain
    }
}

/// One quadrant of a spatial record: its shape and its near and far
/// distances, metres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quadrant {
    pub shape: u8,
    pub near: i32,
    pub far: i32,
}

impl Quadrant {
    pub const fn new(shape: u8, near: i32, far: i32) -> Self {
        Self { shape, near, far }
    }

    fn point(self, distance: i32) -> i32 {
        let d = distance.clamp(self.near, self.far);
        let span = (self.far - self.near).max(1) as f64;
        ((d - self.near) as f64 / span * 32_767.0) as i32
    }
}

/// `0x468580`: a source's level at a whole `distance` and `angle` from the
/// listener; silent past both far ends of its quadrant and the next.
pub fn spatial_level(quadrants: &[Quadrant; 4], distance: i32, angle: u16) -> i32 {
    let q = usize::from(angle >> 14) & 3;
    let next = (q + 1) & 3;
    let beta = i32::from(angle) - (q as i32) * 16_384;
    let (a, b) = (quadrants[q], quadrants[next]);
    if distance > a.far && distance > b.far {
        return SILENT;
    }
    let shape = a.shape;
    let near = shape_curve(shape, a.point(distance));
    let far = shape_curve(shape, b.point(distance));
    let amplitude = (((32_767 - 2 * beta) as i64 * near as i64) >> 15) as i32
        + (((2 * beta) as i64 * far as i64) >> 15) as i32;
    log_level(amplitude)
}

fn shape_curve(code: u8, p: i32) -> i32 {
    shape(code, p)
}

/// A master's level (`0x467460`): `-k` and its inputs, held to `[-k -
/// 10,000, k]`; -10,000 muted.
pub fn master_level(k: i32, inputs: i32, muted: bool) -> i32 {
    if muted {
        return SILENT;
    }
    (-k).wrapping_add(inputs).clamp(-k - 10_000, k)
}

/// One output of a master (`0x477AA0`): its level with the output's offset
/// and the source's spatial level, as a gain.
pub fn output_gain(master: i32, offset: i32, spatial: i32) -> i32 {
    let level = master + offset + spatial;
    if level < SILENT {
        0
    } else if level > 0 {
        32_767
    } else {
        gain_from_level(level)
    }
}

/// The source's angle round the listener (`0x45DE60`): 0 straight along
/// the listener's axis, 32,768 behind, the quarter turns between by the
/// cross product's side; a source on the listener is straight ahead.
pub fn angle(source: [f32; 2], listener: [f32; 2], axis: [f32; 2]) -> u16 {
    let delta = [source[0] - listener[0], source[1] - listener[1]];
    let length = delta[0].hypot(delta[1]);
    let unit = if length > 0.0 {
        [delta[0] / length, delta[1] / length]
    } else {
        [1.0, 0.0]
    };
    let dot = (unit[0] * axis[0] + unit[1] * axis[1]).clamp(-1.0, 1.0);
    let a = (dot.acos() / std::f32::consts::PI * 32_768.0).round() as i32;
    let a = a.clamp(0, 32_768) as u16;
    if unit[0] * axis[1] - unit[1] * axis[0] < 0.0 {
        65_535 - a
    } else {
        a
    }
}

/// The whole metres between two points in the ground plane (`0x401150`,
/// truncated).
pub fn xy_distance(a: [f32; 2], b: [f32; 2]) -> i32 {
    (a[0] - b[0]).hypot(a[1] - b[1]) as i32
}

/// A Doppler history (`0x45E1F0`): the distance's change over the frame as
/// `343 / (343 + rate)`, averaged over the last four.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doppler {
    previous: f32,
    ring: [f32; 4],
    count: usize,
    next: usize,
}

impl Default for Doppler {
    fn default() -> Self {
        Self {
            previous: -1.0,
            ring: [0.0; 4],
            count: 0,
            next: 0,
        }
    }
}

impl Doppler {
    /// This frame's distance over `dt`; the mean of the ring.
    pub fn step(&mut self, distance: f32, dt: f32) -> f32 {
        let input = if distance >= 0.0 && self.previous >= 0.0 && dt > 0.0 {
            343.0 / (343.0 + (distance - self.previous) / dt)
        } else {
            1.0
        };
        self.previous = distance;
        self.ring[self.next] = input;
        self.next = (self.next + 1) % 4;
        self.count = (self.count + 1).min(4);
        self.ring[..self.count].iter().sum::<f32>() / self.count as f32
    }
}

/// `0x45E290`: the Doppler mean as a pitch factor by a source's scale, held
/// to 0.8 to 1.2.
pub fn pitch(mean: f32, scale: f32) -> f32 {
    (1.0 + (mean - 1.0) * scale).clamp(0.8, 1.2)
}

/// A sound object's sixteen channel pointers as its getters read them
/// (research note N1b, `0x45E390`, `0x45E3B0`): the packed word of the map output
/// slot each channel points at, none where no output is attached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Channels(pub [Option<u32>; 16]);

impl Channels {
    /// `0x45E390`: the pointee's low 15 bits; a missing pointer reads 0.
    pub fn gain(&self, channel: usize) -> i32 {
        self.0
            .get(channel)
            .copied()
            .flatten()
            .map_or(0, |packed| (packed & 0x7FFF) as i32)
    }

    /// `0x45E3B0`: the pointee's high word, unsigned; a missing pointer
    /// reads 0.
    pub fn pan(&self, channel: usize) -> i32 {
        self.0
            .get(channel)
            .copied()
            .flatten()
            .map_or(0, |packed| (packed >> 16) as i32)
    }
}

/// N1b's consumer selectors (`n1_getters_spec.json`): which channel a
/// sound's getter reads in each state.
pub mod select {
    /// `0x45E824`, `0x45E837`: the gear change's gain, channel 0 while the
    /// shifting controller's state is 1, 2 or 3, else 1 (its pan is 0).
    pub fn shift_gain(state: i32) -> usize {
        if (1..=3).contains(&state) {
            0
        } else {
            1
        }
    }

    /// `0x47213E`, `0x472321`: the sweetener's first event 3, its second 2.
    pub fn sweetener_gain(which: i32) -> usize {
        if which == 0 {
            3
        } else {
            2
        }
    }

    /// `0x45ECFC`, `0x45ED05`: the turbo's release, 1 for the short one, 2
    /// for the full ones; its pan read is discarded (`0x45ED13`).
    pub fn release(category: i32) -> usize {
        if category == 1 {
            1
        } else {
            2
        }
    }

    /// `0x461DC4`: a collision's channel by the source's kind, 1 to 8 its
    /// own, any other 0.
    pub fn impact(kind: i64) -> usize {
        if (1..=8).contains(&kind) {
            kind as usize
        } else {
            0
        }
    }

    /// `0x47D1D8`, `0x47CF78`, `0x47D296`, `0x47D06E`: the road noise's
    /// four continuous events, left and right and their companions.
    pub fn road(event: usize) -> usize {
        [0, 1, 4, 5][event & 3]
    }

    /// `0x460CBB`..`0x460E09`: a skid event's three gains, IN0 to IN2; the
    /// first event (`j` 0, the left side) 3, 5, 4, the second 0, 2, 1.
    pub fn skid_gain(event: usize) -> [usize; 3] {
        if event == 0 {
            [3, 5, 4]
        } else {
            [0, 2, 1]
        }
    }

    /// `0x460D4B`, `0x460E62`: a skid event's pan, 3 then 1.
    pub fn skid_pan(event: usize) -> usize {
        if event == 0 {
            3
        } else {
            1
        }
    }

    /// `0x46384C`, `0x46387F`: a fountain row of kind 0 reads 0, any other
    /// 1.
    pub fn fountain(kind: i32) -> usize {
        if kind == 0 {
            0
        } else {
            1
        }
    }

    /// `0x47E32F`..`0x47E377`: a woosh's reads, 0, 5 then 3 for the kinds 2,
    /// 3, 5 and 6, 5 then 3 for 9, else 3; the last read is the one its
    /// fields keep.
    pub fn woosh(kind: i32) -> &'static [usize] {
        match kind {
            2 | 3 | 5 | 6 => &[0, 5, 3],
            9 => &[5, 3],
            _ => &[3],
        }
    }

    /// `0x46193A`, `0x461921`: the rain's gain, 1 on the bumper and hood
    /// views (2 and 4) while its event is held, else 0 (the rain's own
    /// fields choose it, `weather::fields`).
    #[allow(dead_code)]
    pub fn rain(view: i32) -> usize {
        if matches!(view, 2 | 4) {
            1
        } else {
            0
        }
    }

    /// `0x461D5E`..`0x461D91`: a collision's fields from its channels: the
    /// impact's gain by its kind and the scrape's (channel 9) every update,
    /// their pans only on the first update after the source is bound
    /// (`+0xBC`), the earlier pans kept after. The impact's gain, the
    /// scrape's, the impact's pan, the scrape's.
    pub fn collision_fields(
        kind: i64,
        first: bool,
        prior_pan: i32,
        prior_scrape_pan: i32,
        channels: &super::Channels,
    ) -> (i32, i32, i32, i32) {
        let channel = impact(kind);
        (
            channels.gain(channel),
            channels.gain(9),
            if first {
                channels.pan(channel)
            } else {
                prior_pan
            },
            if first {
                channels.pan(9)
            } else {
                prior_scrape_pan
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The research's W1 kernel vectors (`w1_ambience_spec.json`).
    #[test]
    fn the_kernels_are_the_originals() {
        for (p, four, eight) in [
            (0, 32767, 32767),
            (63, 32767, 32704),
            (64, 32670, 32703),
            (1000, 31272, 31767),
            (8192, 20207, 24575),
            (16384, 9564, 16383),
            (24576, 2467, 8191),
            (32767, 0, 0),
        ] {
            assert_eq!((shape(4, p), shape(8, p)), (four, eight), "{p}");
        }
        assert_eq!(shape(9, 8192), 8192);
        for (p, zero, two) in [
            (0, 32766, 32764),
            (1000, 32731, 32694),
            (8192, 30261, 27945),
            (16384, 23131, 16328),
            (24576, 12466, 4742),
            (32766, 0, 0),
        ] {
            assert_eq!((shape(0, p), shape(2, p)), (zero, two), "{p}");
        }
        // W3's control 6: config 779 gives -2 at rest, 85 at 30 m/s and 777
        // at its top (`0x477BD0`).
        assert_eq!(physics_speed(30.0), 15707);
        assert_eq!(control_level(shape(7, 0), 779), -2);
        assert_eq!(control_level(shape(7, physics_speed(30.0)), 779), 85);
        assert_eq!(control_level(shape(7, 32767), 779), 777);
        for (amplitude, level) in [
            (0, -10000),
            (1, -8429),
            (2, -8078),
            (32, -5995),
            (512, -3612),
            (8192, -1204),
            (16384, -602),
            (32766, -1),
            (32767, -1),
        ] {
            assert_eq!(log_level(amplitude), level, "{amplitude}");
        }
        for (level, gain) in [
            (-10000, 0),
            (-9000, 0),
            (-6000, 0),
            (-2000, 3272),
            (-1204, 8182),
            (-603, 16346),
            (-602, 16365),
            (-601, 16384),
            (-1, 32692),
            (0, 32767),
        ] {
            assert_eq!(gain_from_level(level), gain, "{level}");
        }
        assert_eq!(master_level(550, 900, false), 350);
        assert_eq!(master_level(550, -20000, false), -10550);
        assert_eq!(master_level(550, 20000, false), 550);
        assert_eq!(master_level(1750, 0, true), -10000);
        // The fountains' master at 900, near: -1,976 and -1,751 millibels.
        assert_eq!(output_gain(-900, -1075, -1), 3364);
        assert_eq!(output_gain(-900, -850, -1), 4359);
        assert_eq!(output_gain(-900, -1075, SILENT), 0);
    }

    /// W2's traffic quadrants: 5 m ahead the first point is 0 and the next
    /// quadrant's 910; past both far ends, silence.
    #[test]
    fn a_source_fades_by_its_quadrant() {
        let traffic = [
            Quadrant::new(6, 5, 70),
            Quadrant::new(4, 4, 40),
            Quadrant::new(6, 1, 25),
            Quadrant::new(4, 4, 40),
        ];
        assert_eq!(traffic[1].point(5), 910);
        assert_eq!(spatial_level(&traffic, 5, 0), -1);
        assert_eq!(spatial_level(&traffic, 71, 0), SILENT);
        // Behind, it is gone by 40 m where ahead it is still heard.
        assert_eq!(spatial_level(&traffic, 41, 32768), SILENT);
        assert!(spatial_level(&traffic, 41, 0) > SILENT);
        let near = spatial_level(&traffic, 10, 0);
        let far = spatial_level(&traffic, 50, 0);
        assert!(near > far && far > SILENT, "{near} {far}");
    }

    /// The research's pan vectors: ahead 0, behind 32,768, the left 49,151, the
    /// right 16,384 (`0x45DE60`, the listener's axis along +x).
    #[test]
    fn the_angle_runs_round_the_listener() {
        let axis = [1.0, 0.0];
        assert_eq!(angle([10.0, 0.0], [0.0; 2], axis), 0);
        assert_eq!(angle([-10.0, 0.0], [0.0; 2], axis), 32768);
        assert_eq!(angle([0.0, -10.0], [0.0; 2], axis), 16384);
        assert!(angle([0.0, 10.0], [0.0; 2], axis).abs_diff(49151) <= 1);
        assert!(angle([3.0, 4.0], [0.0; 2], axis).abs_diff(55862) <= 2);
        assert!(angle([3.0, -4.0], [0.0; 2], axis).abs_diff(9673) <= 2);
        assert_eq!(angle([0.0; 2], [0.0; 2], axis), 0);
    }

    /// W2's Doppler: closing at 1 m a 0.02 s frame is 1.17 a frame, its
    /// mean with the first frame's 1 is 1.085; the traffic's pitch at a
    /// mean of 0.5 is 0.835, at 0.1 held to 0.8.
    #[test]
    fn the_doppler_follows_the_distance() {
        let mut doppler = Doppler::default();
        assert_eq!(doppler.step(100.0, 0.02), 1.0);
        let mean = doppler.step(99.0, 0.02);
        assert!((mean - 1.085_324_3).abs() < 1e-5, "{mean}");
        assert!((pitch(0.5, 0.33) - 0.835).abs() < 1e-6);
        assert_eq!(pitch(0.1, 0.33), 0.8);
        assert_eq!(pitch(3.0, 0.33), 1.2);
    }
}
