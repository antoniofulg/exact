# @exact/maps: drives by hand

What the agent cannot judge: whether the map looks and feels like the
platform's own, the real tiles (the agent draws plain ones, LLP 1133.021
§12), and the Android map, which needs a Maps SDK key (§15 question 7).
Use LLP 1133.020's test devices. Record the date, the OS version, the
device and what happened beside each step when you run it.

## Web: Chrome, Safari and Firefox

Build and serve Map Demo: `bun host/web/dev.mjs --app map-demo`, then open
the URL it prints.

1. **Tiles.** See OpenStreetMap's map of San Francisco's north-east corner
   at street level, four red pins with their names below, and
   "© OpenStreetMap contributors" at the bottom right.
2. **Select on the map.** Click the Ferry Building pin. See it grow and
   darken, "Selected: ferry" at the top, and "Pins selected on the map: 1".
3. **Select by button.** Click Coit Tower below the map. See the Coit Tower
   pin selected and the count unchanged.
4. **Gestures.** Drag the map; scroll the wheel over it (or pinch on a
   trackpad); the map pans and zooms about the pointer. After each, the
   "Zoom:" line changes to the zoom the map came to rest at.
5. **Keyboard.** Tab to the map; the arrow keys pan it, `+` and `-` zoom.
6. **Screen reader.** With VoiceOver (Safari) the map is announced as "Map of
   stores…" and each pin by its title.

## iPhone (iOS 17 or later) and iPad

`bun host/apple/build.mjs --ios --device --run map-demo-apple`.

1. **The platform's map.** See MapKit's map with four red balloon markers,
   titles below them, Apple's legal label at the bottom left. In Dark Mode
   the map is dark.
2. **Select.** Tap the Ferry Building balloon: it enlarges, "Selected:
   ferry", the count 1. Tap the map away from the markers: "No store
   selected".
3. **Gestures.** Pan, pinch, rotate with two fingers (the compass appears),
   tilt with a two-finger vertical drag. The "Zoom:" line follows each
   pinch once the map rests.
4. **VoiceOver.** Each marker is an element named by its title.
5. **Time to the map.** From launch, note how long the map's box stays
   empty before the map shows (LLP 1133.021 D21: the package loads after
   first pixel). Record it.

## Mac (macOS 14 or later)

`bun host/apple/build.mjs --run map-demo-apple`. The same as the iPhone,
with a trackpad: pinch, rotate, scroll to pan, the zoom controls at the
bottom right; click a marker to select it.

## Apple TV (tvOS 17 or later)

`bun host/apple/build.mjs --tvos --device --run map-demo-apple`. The zoom
buttons show (no pointer); press Zoom in: the map zooms one step and the
"Zoom:" line reads one more. Swipe on the remote to pan. The map neither
rotates nor tilts.

## Apple map style on real tiles (iOS, macOS, tvOS)

Under the agent, plain tiles replace MapKit's map content (LLP 1133.021 §12),
so check `apple.mapType` and `apple.emphasisStyle` in a live non-agent launch
on iPhone/iPad, Mac and Apple TV:

1. **Satellite and hybrid.** Launch Map Demo with `apple.mapType="satellite"`:
   real satellite imagery draws under the markers and Apple's legal label stays
   visible. Repeat with `apple.mapType="hybrid"`: satellite imagery draws with
   road and place labels.
2. **Muted standard and emphasis.** Launch with `apple.mapType="mutedStandard"`,
   then with `apple.emphasisStyle="muted"` alone: both show muted standard road
   tiles in Light and Dark Mode. Launch with
   `apple.mapType="mutedStandard" apple.emphasisStyle="default"`: default
   emphasis wins over `mutedStandard`.
3. **Clear.** Bind the map to an optional enum starting at `"satellite"` and add
   a button that sets it to `none` in an Android app created with `bun exact.mjs new <dir> --with android` (with `@exact/maps` and a Maps SDK key configured):
   ```contract
   state mapType: option<enum<"standard", "satellite">> = some("satellite")
   action clearStyle
     mapType = none
   ```
   Replace any style props from step 2 on `exact-map` with `apple.mapType=mapType`
   and add a button in the button row:
   ```contract
   button press=clearStyle
     text "Clear style"
   ```
   Launch with satellite tiles visible, then press **Clear style**: the same map
   switches visibly from satellite imagery back to the standard default road tiles
   (or the configuration `MapsModule.hatch` set before the first write).

## Android phone with Google Play services

Needs a Maps SDK key restricted to `com.exact.mapdemo` and the debug
signing certificate's SHA-1 (LLP 1133.020 §3.2 item 6), given privately.
Never commit it.

`EXACT_GOOGLE_MAPS_API_KEY=<key> bun scripts/agent-android.mjs build map-demo --apk`,
then install the APK. See `packages/maps/test/android.mjs` for what the
build checks.

1. **The map.** Google's map with four red markers. Without the key (a
   development build), the build warned, the map's box says the key is
   missing, the log has `map <id>: no Maps SDK key`, and no `load` comes
   (the SDK would throw "API key not found" as the map is made).
2. **Select.** Tap a marker: "Selected: …", the count 1. Tap a button
   below: that marker selected, the count unchanged.
3. **Gestures.** Pan, pinch, rotate, tilt. The "Zoom:" line follows once the
   camera is idle. If the map does not pan, hosted views do not yet take
   touches (LLP 1133.021 §9 item 4): record it.
4. **Lifecycle.** Leave the app and come back; rotate the phone. The map
   keeps its camera and markers.
5. **Badges.** Tap "Prices" to show pill markers (`$24`, `$18`, `4.9 ★`) beside
   the Union Square pin. Toggle system dark theme and font size: badges adapt
   without losing selection; TalkBack announces `<title>, <label>`.
6. **A phone without Play services** (if one is at hand): the SDK's own
   message in the map's box.
7. **Map style on real tiles (`android.mapType`, `android.mapId`).** Under the
   agent, plain tiles (`MAP_TYPE_NONE`) replace Google Maps content
   (LLP 1133.021 §12), so check both words in a live non-agent launch with a
   Maps SDK key:
   - Launch with `android.mapType="satellite"`, then `"hybrid"`, then
     `"terrain"`: real satellite, hybrid road-labelled imagery and terrain tiles
     draw under the markers with Google's logo visible.
   - Bind `android.mapType` to an optional enum starting at `"satellite"` with a
     button that clears it to `none` in `apps/map-demo/app.contract`: pressing
     the button switches the same map back to normal road tiles (or the map
     type `MapsModule.hatch` set before the first write) without dropping the
     camera or markers.
   - Launch with `android.mapId="<Google Cloud map ID>"`: the map renders the
     cloud style configured for that ID. Changing `android.mapId` at run time
     logs one refusal naming `android.mapId` and keeps the existing map, camera
     and markers.

## Marker images (web, Apple, Android)

Add two category PNGs under `assets/` (for example a `64×80` pin at `width=32,
height=40, anchor=none, selected=none`, and a `192×192` area marker at `width=96,
height=96` with `anchor=some(MapMarkerAnchor(x=0.5, y=0.5))` and a second
`selected` PNG; markers without an image pass `image=none`):

1. **Placement and sharpness.** Both images draw crisply at `32×40` and `96×96`
   logical pixels on Retina / high-DPI displays. Zoom in and out: the pin's
   bottom tip and the area's centre remain fixed on their coordinates.
2. **Selection.** Tap the pin: it enlarges to `1.06×` about its bottom tip
   without shifting the tip and stacks above neighbouring markers. Tap the area:
   it swaps to its `selected` picture at `96×96` without scaling and stacks
   above neighbouring markers.
3. **Fallback.** Point one marker at a missing `assets/` path: the platform's
   default marker draws in its place, never an empty box.
