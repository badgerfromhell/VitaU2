//! The career's story from stage 0 to 6 (N39,
//! `tools/research-next/n39_story_spec.json`): which kernel moves each part
//! of it, pinned to N39's joined table.
//!
//! The story is no table of its own in the original: each stage ends by
//! N21's gate (`0x532C60`) and advance (`0x528320`), D-Day's B alone at
//! stage 0 (N45, `career_dday`), its races and mandatory objectives after;
//! the sponsors are offered by the stage's wins and the previous stage's
//! average (`0x500670`, `career_sponsor`); the cars open by the unlock
//! table's column for the region (`0x513C50`, `career_dday::car_unlocked`);
//! stage 6, the final race won, builds no list and no stage 7 (`0x527D30`);
//! the final race's outro is `Scene15` won and `Scene16` lost, none when it
//! was started from the crib's World Map (`+0xD27`, the table's `replay`;
//! `0x513A50`, `movie_queue::race_outro`). This module holds the
//! table's tests; the kernels live where the port already had them.
