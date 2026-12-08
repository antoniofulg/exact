# @exact/maps

`exact-map` draws a platform map: MapKit (`MKMapView`) on iOS, macOS and tvOS,
the Google Maps SDK on Android, and the app's configured raster tiles on the
web (LLP 1133.021).

## Marker images

`MapMarker.image` draws an app-bundled image from `assets/` as a map marker
across Apple (iOS, macOS, tvOS), Android, and the web:

```contract
use MapMarker, MapMarkerAnchor, MapMarkerImage from "@exact/maps"

derive pin = MapMarker(
  id="cafe", latitude=37.7955, longitude=-122.3937,
  title=some("Cafe"), badge=none,
  image=some(MapMarkerImage(src="assets/pin-cafe.png", width=32, height=40, anchor=none, selected=none)),
  zIndex=some(10)
)
derive area = MapMarker(
  id="north-beach", latitude=37.8024, longitude=-122.4058,
  title=some("North Beach"), badge=none,
  image=some(MapMarkerImage(
    src="assets/area.png", width=96, height=96,
    anchor=some(MapMarkerAnchor(x=0.5, y=0.5)),
    selected=some("assets/area-selected.png")
  )),
  zIndex=some(5)
)
```

Contract record constructors require every declared field (`type-record-missing`
if a field is omitted):

- Existing `MapMarker(...)` calls without a marker image must pass `image=none`.
- Default image presentation in `MapMarkerImage(...)` requires `anchor=none,
  selected=none`.

Field rules:

- `src` is a path under `assets/`, resolved from the running generation via
  `context.asset(path)`. Remote URLs, `data:` URLs, and paths escaping
  `assets/` resolve to nothing.
- `width` and `height` are required logical sizes in CSS px (`1` to `128`), so
  every platform draws the bitmap at the same size regardless of pixel density.
- `anchor` is `option<MapMarkerAnchor>` with `x` and `y` in `[0, 1]` measured
  from the image's top-left corner. Pass `anchor=none` for the default
  `(0.5, 1.0)` (bottom centre).
- `selected` is `option<string>` naming an alternate `assets/` path drawn when
  the map's `selected` matches the marker's `id`. Pass `selected=none` to scale
  `src` to `1.06×` about its anchor when selected. Either way, the selected
  marker stacks above other markers.
- Source images on Apple, Android, and the web are capped at `16,384` px on
  each side.
- When both `image` and `badge` are set on a marker, `image` wins and the
  accessible name uses `title` (or `id`), omitting `badge.label`.
- A missing, out-of-range, oversized (`> 16,384` px on either side), or
  unreadable `src` falls back to the platform's default marker; a missing,
  oversized, or unreadable `selected` image falls back to `src` scaled `1.06×`.
  Decoded images are cached in a bounded cache on Apple and Android so many
  markers sharing one category asset decode once.

## Apple map style

On iOS, macOS and tvOS, `exact-map` accepts two optional MapKit style words:

- `apple.mapType`: `"standard"`, `"satellite"`, `"hybrid"`, or `"mutedStandard"`
- `apple.emphasisStyle`: `"default"` or `"muted"`

```contract
exact-map latitude=37.7946 longitude=-122.404 zoomLevel=15 apple.mapType="satellite" width="100%" height=240
```

Both words map to [`MKMapView.preferredConfiguration`](https://developer.apple.com/documentation/mapkit/mkmapview/preferredconfiguration):

- `"standard"` selects [`MKStandardMapConfiguration`](https://developer.apple.com/documentation/mapkit/mkstandardmapconfiguration) with `.default` emphasis.
- `"mutedStandard"` selects `MKStandardMapConfiguration` with `.muted` emphasis.
- An authored `apple.emphasisStyle` wins over `"mutedStandard"` (so `apple.mapType="mutedStandard" apple.emphasisStyle="default"` uses `.default`) and written alone selects `MKStandardMapConfiguration` with that emphasis.
- `"satellite"` selects [`MKImageryMapConfiguration`](https://developer.apple.com/documentation/mapkit/mkimagerymapconfiguration) and `"hybrid"` selects [`MKHybridMapConfiguration`](https://developer.apple.com/documentation/mapkit/mkhybridmapconfiguration). On both, `apple.emphasisStyle` does nothing and is not refused.
- Writing neither word never writes `preferredConfiguration`. The first authored write saves the configuration then in force, and clearing both words restores it.
- Neither word sets anything on Android or the web.

## Android map style

On Android, `exact-map` accepts two optional Google Maps style words:

- `android.mapType`: `"normal"`, `"satellite"`, `"hybrid"`, or `"terrain"`
- `android.mapId`: a Google Cloud map ID string

```contract
exact-map latitude=37.7946 longitude=-122.404 zoomLevel=15 android.mapType="terrain" android.mapId="8e0a97af9386fef" width="100%" height=240
```

- `android.mapType` maps to [`GoogleMap.setMapType`](https://developers.google.com/android/reference/com/google/android/gms/maps/GoogleMap#setMapType(int)) (`MAP_TYPE_NORMAL`, `MAP_TYPE_SATELLITE`, `MAP_TYPE_HYBRID`, `MAP_TYPE_TERRAIN`). Writing no `android.mapType` never writes `mapType` outside the agent's plain-tile substitute. The first authored write snapshots the map type then in force (saved across activity recreation), and clearing it restores that snapshot. Unknown values are refused with a journal and log line naming `android.mapType`, deferring `MapView` creation, `load` and `MapsModule.hatch` on an invalid initial render and preserving the last valid map state on updates.
- `android.mapId` is a creation-time setting passed to [`GoogleMapOptions.mapId`](https://developers.google.com/android/reference/com/google/android/gms/maps/GoogleMapOptions#mapId(java.lang.String)) when constructing `MapView`. An unsaid or blank `android.mapId` leaves `MapView(context)` untouched. Changing `android.mapId` after mount is refused with one journal and log line naming `android.mapId`, keeping the existing `MapView`, camera and markers.
- Under the agent (unless bound with `--bind maps`), plain tiles (`MAP_TYPE_NONE`) still win over `android.mapType`.
- Neither word sets anything on Apple hosts or the web.

## Access hatch (`MapsModule.hatch`)

- **Apple:** Authored Apple style words are applied before the first
  `MapsModule.hatch` call and before each subsequent hatch call after props
  change. Because `@exact/maps` owns `preferredConfiguration` whenever either
  word is authored, `MapsModule.hatch` must not also set
  `preferredConfiguration` on a map that writes `apple.mapType` or
  `apple.emphasisStyle`. On a map that writes neither word, `MapsModule.hatch`
  still owns `preferredConfiguration`.
- **Android:** Authored `android.mapType` is applied in setup before
  `MapsModule.hatch` runs at `onMapReady`. Because `@exact/maps` owns `mapType`
  while `android.mapType` is authored, `MapsModule.hatch` must not also set
  `mapType` on a map that writes `android.mapType`. On a map that writes no
  `android.mapType`, `MapsModule.hatch` still owns `mapType` and `setMapStyle`.

## Known differences

- **Replaced platform provider:** A provider bound in place of
  `@exact/maps/apple` or `@exact/maps/android` that ignores the platform's
  style words leaves the map as if unsaid, with no build error.
- **Computed values:** A computed `apple.mapType`, `apple.emphasisStyle` or
  `android.mapType` must have an enum type whose cases are a subset of the
  declared cases (for example
  `state mapType: option<enum<"normal", "satellite">> = some("satellite")`),
  not a `string` slot or a conditional of bare string literals.
- **Cross-host props updates on computed changes:** When a computed platform
  style word changes at run time, other platforms' providers receive a props
  update in which nothing they read changed and act as on any update: the web
  map redraws its markers, while Android reconciles selection only when
  `selected` or `markers` changed. A literal style word never changes at run
  time.
