//! The manual the game puts beside the saves (`<data folder>/save/
//! SAVE_MANUAL.txt`, a request of 2026-11-09): what every line of
//! `career.txt` and `savegame.txt` means and what changing it does. Written
//! when it is missing or out of date; a test holds it to every key the save
//! reads (`savegame`).

/// Its name beside the saves.
pub const FILE: &str = "SAVE_MANUAL.txt";

pub const TEXT: &str = concat!(
    env!("NFSU2_APP_CAPS"),
    " - THE SAVE FILES\n",
    env!("NFSU2_APP_RULE"),
    r#"=================

The game keeps its saves as plain text in "#,
    env!("NFSU2_DATA_ROOT"),
    r#"/save/. They are
yours: nothing is locked, there is no checksum, and you may change, add or
delete any line with any text editor (VitaShell's, or on a PC over USB).
Make a copy first if you care about the career.

  career.txt     the career: garage, bank, races won, messages, where the car was
  savegame.txt   the Developer save (Developer > Streaming > Career stage set
                 to a number): every car driven, by model
  settings.txt   the options and the buttons (its own comments explain it)
  quickrace.txt  the Quick Race menus' last choices
  records.txt    the race records: each track's best time, best lap or
                 drift score (see THE RACE RECORDS below)
  boot.txt       where the next start goes (the game writes and reads it; leave it)
  profiles/<name>/  each profile's own career.txt, quickrace.txt and
                 records.txt, same format (profile.txt names the active one)
  <name>/<name>  a PC profile, its folder copied from the PC game's save
                 folder as it is there (its <name> DVD n and <name> Magazine
                 n covers beside it): listed as "<name> (PC)" beside the
                 Vita's own profiles, so both can be kept. Loading it reads it
                 into <name>/career.txt, which its career then saves, and its
                 race records into <name>/records.txt; the PC file itself is
                 never written. Copy a newer PC file over it and the next
                 load reads that one (the old career.txt and records.txt go
                 to deleted/).

This manual is rewritten by the game when it changes; your notes belong in
another file.


BACKUPS AND THE LAST LINE
-------------------------
Every save the game writes (career.txt, savegame.txt, settings.txt,
quickrace.txt, records.txt, profile.txt, My Cars) ends with the line

  # end of file: a save without this line reads as cut short

Keep it: a file that has lost it reads as a write that was cut short. The
game writes each save to <file>.new first and renames it into place, then
copies it to <file>.bak. When a save is loaded and the file is missing, has
no end line, fails the check below (career.txt and savegame.txt) or is not
UTF-8 text (the others), the game loads <file>.new or <file>.bak instead,
whichever is whole and passes, puts the file it passed over aside as
<file>.refused, and says so on a save_backup line in the runlog. With no
good copy, a settings.txt that does not read is kept as settings.txt.unread
and the game starts from its defaults. So to start a career over by hand, delete
both career.txt and career.txt.bak (Start New Career in the game writes
over both).


HOW A LINE READS
----------------
  key=value        one setting a line
  # anything       a comment, ignored
  (blank line)     ignored

Names or hex: races, sponsors, shops, messages and parts are written by
their names (S5_STREET_23, EUROLITE, CC_PERF_SHOP, 240SX_KIT01_FRONT_BUMPER).
Something with no name the game knows is written as eight hex digits
(803EB1BE). Either form reads back; names are case sensitive. A list is
comma separated with no spaces.

A line the game does not know, or whose value does not read, is not
dropped silently: see "WHEN SOMETHING IS WRONG" at the end.


THE TOP OF THE FILE
-------------------
version=2        the file's format. 1 (older builds) still reads. Keep it
                 the first line that is not a comment.
name=Player      the profile's name, 1 to 15 letters or digits (career.txt).
current=MIATA    the car in use in the Developer save (a folder in CARS).


MONEY AND PROGRESS
------------------
bank=500         cash. Any whole number from 0 to 4294967295.
races_entered=12 races entered, the status screen's Races Entered (its Win
                 Percent is the races won over it). Each race engaged adds
                 one: Accept on its prompt in the world, or Yes on the crib
                 map's question (and Developer > Races). A restart does
                 not. Absent in an older save, which counts its races won.
career_stage=2   the stage the career has reached, 0 (D-Day) to 6. The maps,
                 shops and races offered follow it. Raising it skips the
                 stages between; the races and shoots of a skipped stage
                 stay unwon.
career_started=1 1 once the career's opening has played; 0 plays it again
                 at the next start.
opening_pending=0  1 once stage 0's three opening races are counted, and
                 stage 0 then lists nothing; leave it.
opening_open=1   1 once the first of D-Day's two calls is heard; stage 0
                 lists no race before it; leave it.
tutorial=9,0,0   the first night's tutorial: its step (9 when done) and
                 two marks (a message read, the messages closed); leave it.
won=DDAY_EVENT_A,...   the races won, in the order won. Delete one to race
                 it again; add one (by its name) to mark it won. A race
                 named here that the game does not know is reported.
registered=...   races whose result was registered but never posted (a win
                 thrown away by Restart). Usually absent.
opened=...       magazine and DVD shoots opened and not yet done.
places_started=...  special places whose task was started and has not ended
                 (a magazine's meeting); its place stays on the map and its
                 meeting offers the task again. Delete one with its task.
arrived=...      shoots whose dialog has opened by itself at their first
                 arrival; delete a DVD's to have it open again.
listed=...       the races on the map at the last look, in their slots; each
                 stays there until won. Delete the line to draw them afresh.
reputation=0,1200,200   reputation earned at each stage, stage 0 first.
reputation_uncounted=0,2   races first won from the crib's World Map at each
                 stage, stage 0 first: they pay no reputation and do not
                 count in the stage's average.
outruns=0,1      outruns won at each stage, stage 0 first.
sponsors=none,none,EUROLITE   the sponsor signed at each stage, stage 0
                 first; none for a stage with none.
shops_seen=...   shops whose first-visit movie has played; delete one to
                 see it again.
shops_found=...  shops found (driven to). A shop that must be found first
                 only opens its locked rows once it is in this list.
tournament=...   a U.R.L. tournament under way: its rounds' places. Delete
                 the line to drop the tournament.
pickups=00,07,04 cash pickups collected, by number (hex). Delete one to
                 collect it again.
map_hidden=drag,garage   what the World Map's legend has crossed out of the
                 maps: circuit, drag, street_x, drift, sprint, url, suv,
                 graphics_shop, body_shop, performance_shop, car_lot,
                 car_specialties, garage, special_events. Absent when all
                 show.
outrun_sms_purged=1   the game's own repair marker; leave it.


WHERE THE CAR WAS
-----------------
resume=-881.294,-891.568,18.571,97.69,87
                 x, y, z in metres, heading in degrees, and the city's
                 stream record the car stands in. The game puts the car back
                 there. The record must be one of the city's (the game says
                 so if not); delete the line to start at the crib.


TEXT MESSAGES
-------------
messages_pending=29   how many are unread (the game recounts it on load).
messages_envelope=1   1 flashes the HUD's envelope.
message=SMS_INSTRUCTION,read,filed
                 one line a message, in the inbox's order (up to 256): its
                 name, then any of
                   read      opened
                   popup     its pop-up has shown
                   deleted   deleted from the inbox
                   filed     filed
                 and, for generated messages only, body:XXXXXXXX,
                 argument:XXXXXXXX, subject:XXXXXXXX (hex). Delete a line to
                 lose that message; the game will not send it again unless
                 its trigger comes round again.
messages=...     the old (version 1) form of the same, one hex string.


THE OBJECTIVE MANAGER
---------------------
objectives=0001...   400 bytes in hex: the career's speech queue, its
                 clocks and the opening races' count. Not meant for editing;
                 deleting the whole line clears the queued speech and its
                 timers.


THE CARS
--------
career.txt keeps the career's garage; savegame.txt keeps every car driven
outside the career, by model. Both use the same lines under a prefix:

  garage_car=0           the garage slot in use, 0 to 4
  garage.0.model=MIATA   slot 0's car (a folder in CARS); every slot used
                         needs this line
  car.MIATA.<field>=...  in savegame.txt, the Miata's lines

Each car's fields, after its prefix (garage.0. or car.MIATA.):

parts=front:DC3FF74C,hood:3337CDE8
                 the body parts fitted, by slot, each a part's name or hash.
                 Slots: front, rear, skirt, spoiler, hood, roof, head
                 (headlights), tail (tail lights), mirrors, exhaust, wide
                 (the wide body kit). A slot not listed is stock. Empty: all
                 stock.
performance=weight:0,transmission:1,nitrous:0,engine:3,turbo:0,suspension:1,brakes:0,ecu:1,tires:0
                 the performance shop's level per category: 0 stock,
                 1 Street, 2 Pro, 3 Extreme. A category not listed is 0.
                 (Version 1 wrote nine bare numbers in this order.)
perf_parts=16,19 the performance parts fitted one by one, by number, when
                 they are not a whole level's set (0 to 67). Usually absent.
owned=...        body and visual parts bought, by name or hash.
owned_perf=0,1,2 performance parts bought, by number.
owned_custom=96:CARBON FIBRE
                 the carbon fibre conversions bought, by slot (93 the body
                 kit, 96 the trunk) and part. Usually absent.
unique=...       unique parts' bonuses won (0 to 9).
brands=...       the brand each fitted performance part shows, in order
                 (hash; FFFFFFFF none).
spent=99075      what the car's purchases have cost, the status screen's
                 Total Spent On Car. Absent for 0.
custom=29:C1B1CF5A,63:22E529A6
                 the visual customisation: slot number (0 to 169) and the
                 part in it (paints, vinyls, decals, neon, audio...).
tuning.<profile>.<setting>=<value>
                 the dyno's tuning. Profiles: circuit, drag, drift,
                 street_x, url. Each setting is a slider from -100 to 100,
                 0 at rest (only settings off 0 are written; a missing one
                 is 0). Settings:
                   front_springs front_shocks front_sway_bar front_lowering
                   rear_springs rear_shocks rear_sway_bar rear_lowering
                   steering_ratio final_drive_ratio
                   1st_gear 2nd_gear 3rd_gear 4th_gear 5th_gear 6th_gear
                   rate_of_depletion nitrous_torque brake_bias
                   front_tire_grip rear_tire_grip
                   front_downforce rear_downforce
                 and two curves of nine points, each -100 to 100:
                   ecu_curve=-67,6,25,20,13,6,0,0,11
                   turbo_curve=0,0,0,0,0,0,0,0,0
                 A setting only works while a part that tunes it is fitted
                 (as at the dyno); the value is kept either way.
tuning=0:6464... the old (version 1) form, a profile's 41 bytes in hex.


THE RACE RECORDS (records.txt)
------------------------------
Each track's best, as the PC game keeps it in its profile. It is written at
the end of every race the game closes, won or not: a career race, a Quick
Race or a test run (a race quit from the pause menu keeps nothing). One line
a track, direction and lap count, under a comment naming them:

  # (4001) CC Outer Loop #1, forward, 3 laps: 1:18.07
  record=4001,forward,3,312280

The value is a race's best lap (its finish time when it made no lap) in race
ticks, 4000 to a second (312280 is 1:18.07), or a drift's best lap's points.
A race's time is replaced by a shorter one. A drift's is replaced when a
later drift's whole score beats it, and then holds that drift's best lap's
points, as on the PC. The crib's World Map and Quick Race's track screen
show the least time (or the most points) of the track and direction, any
lap count. Delete a line to forget that record, or the file to forget them
all; at most 320 are kept.


WHEN SOMETHING IS WRONG
-----------------------
When the career loads (Continue on the main menu, or a start straight into
the city), the game checks the file. If any line cannot be used and its backup
(career.txt.bak) passes, the backup is loaded and the file kept as
career.txt.refused (see BACKUPS above). Otherwise it does not load the
career: it stays on (or goes back to) the main menu and lists the lines,
for example

  line 12: bank=lots: its value does not read
  line 4: won: S5_street_23: S5_street_23 is not a race or mission the game knows
  line 30: garage.0.model=MIATAX: no car MIATAX in the game's CARS folder

Fix or delete those lines and choose the career again. Nothing in the file
is changed by the check. A line the game does not know at all ("not a line
the save knows") is a typo in its key.

The run log (in "#,
    env!("NFSU2_DATA_ROOT"),
    r#") has the same list on a save_check line.
"#
);

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key and value word the save reads is in the manual.
    #[test]
    fn the_manual_names_every_line() {
        for key in [
            "version=",
            "name=",
            "current=",
            "bank=",
            "races_entered=",
            "career_stage=",
            "career_started=",
            "opening_pending=",
            "opening_open=",
            "tutorial=",
            "won=",
            "registered=",
            "opened=",
            "places_started=",
            "arrived=",
            "listed=",
            "reputation=",
            "reputation_uncounted=",
            "outruns=",
            "sponsors=",
            "shops_seen=",
            "shops_found=",
            "tournament=",
            "pickups=",
            "map_hidden=",
            "outrun_sms_purged=",
            "resume=",
            "messages_pending=",
            "messages_envelope=",
            "message=",
            "messages=",
            "objectives=",
            "garage_car=",
            "parts=",
            "performance=",
            "perf_parts=",
            "owned=",
            "owned_perf=",
            "owned_custom=",
            "unique=",
            "brands=",
            "spent=",
            "custom=",
            "tuning=",
            "record=",
            "records.txt",
        ] {
            assert!(TEXT.contains(key), "{key}");
        }
        for word in crate::savegame::TUNING_PROFILE_KEYS
            .iter()
            .chain(crate::savegame::TUNING_SETTING_KEYS.iter())
            .chain(crate::savegame::PERFORMANCE_KEYS.iter())
            .chain(crate::savegame::MESSAGE_FLAGS.iter())
            .chain(crate::savegame::MESSAGE_OVERRIDES.iter())
            .chain(crate::savegame::MAP_CATEGORIES.iter())
        {
            assert!(TEXT.contains(word), "{word}");
        }
        assert!(!TEXT.contains('\r'));
    }
}
