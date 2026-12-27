# Changelog

What each public release of VitaU2 changed, newest first.

## 0.92.3

The first release after 0.91.4. Install it over the old one with the setup,
which prepares the world for the Vita again: this release reads a new
`cooked/v25` folder, and the older `cooked/` folder on the card can be
deleted afterwards. Saves are kept. Both players of a LAN race need this
release.

### New

- **LAN play in every race mode**: Circuit, Sprint, Drag, Drift, Street X,
  Lap Knockout and a LAN Outrun; a server Filter, View Car, Track Map and LAN
  Options; a page of players while others load.
- **More of Bayview drawn**: 41 more pieces of scenery, and the test tracks'
  whole surroundings.
- **More of the world solid**: posts, pumps, lamps, the cement trucks, the
  freeway's pillars and other upright faces. Racers and struck traffic knock
  props down, loose props hit walls and each other.
- **Car Specialties**: its own screens, labels and pictures; Test N2O Purge;
  spinners that show and turn; the hydraulics' points, camera and replay.
- **Replay**: the original's own camera cuts, its icons and touch.
- **Race HUD as the original's**: the countdown, Time Behind, the drift's
  angle, the shift light, the red line, the minimap's order, the
  neighbourhood's name.
- **Light and shadow**: traffic's shadows and light, racers lit near and far,
  Horizon Fog and Light Trails as options, more in the mirror.
- **Sound**: wind, wooshes of scenery, racers and traffic, landings by axle,
  the shops' and photo shoots' sounds, Rachel in the shops and before a race,
  music in the crib, each shop's own music bed, a gear change's flame and pop.
- **Touch** on the title, EA GAMES TRAX, Race Stats, the car lot, the
  sponsor's contract, the replay and the LAN screens; a question's whole Yes
  and No boxes.
- **Career**: Return to World Map; part names in every language.

### Fixed

- **Crashes from a full memory**: about 75 MB less held, the largest blocks
  cut, and a refused load is tried again and no longer ends the game. A shop
  entered right after a load no longer runs out.
- **A start that fails** names its missing files.
- **Purchases that were never saved** now are: a shop left with START, a car
  picked at a garage's door, most purchases in the pause menu's garage.
- **Career**, played through in 54 orders: five faults fixed. A race from the
  crib's map pays nothing and a photo shoot pays, as the original; the
  Graphics cart charges nothing for no change.
- **Kerbs** shake the car and no longer throw it.
- **Small steering**: the front wheels never turned by less than 2.86
  degrees; now they follow the stick.
- **Driving**: the original's top speed on a stock car until an ECU package,
  heavier parts' inertia, grip in the rain and with an overfilled nitrous
  bottle, unique transmission and turbo parts working, a little more speed
  kept in a hard corner.
- **Racers** steer without jerks, go back to their line after a pass or a
  hit, and no drag racer hangs on a wall.
- **Shops**: 24 body kits drawn turned, shrunk or short; split hoods' doors
  and engine bays; seven rims drawn open; painted rims lit; the glass,
  shadows and glows soft; the windshield's decal view clear of the glare.
- **The start line's paint** and the main menu's blinking lamps.
- **A replay in the rain** grips as the race did.
- **Sound**: pops and hydraulics that never ended now end; the mix no longer
  clips at a race's start (the countdown's revs and the launch).
- **LAN**: malformed or hostile packets are refused; a pause holds nothing
  and a lost server returns to the server list.

### Faster

- **Hitches gone**: traffic's helper threads no longer wait behind loading
  (stalls of 20 to 400 ms), and the collision merge, 97 ms each at the
  median, is gone.
- **Spare cores used**: the racers' steps, culling and traffic.
- **Cheaper frames**: 4 to 12% fewer draws with the new cook; the draws, the
  car's light, traffic, rain and the HUD cheaper, 4 to 6 ms a frame by
  estimate; the outrun rivals' long steps made short.
- Records are written in the background.

## 0.91.4

The first public release.
