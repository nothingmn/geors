# Geors.Client

A typed .NET 10 client for the two HTTP surfaces this fork serves:

| Surface | Base URL | Contract |
|---|---|---|
| raw geors API | `http://10.0.0.242:2322` | `playbooks/05-api-reference.md` |
| composed `/v1` sidecar | `http://10.0.0.242:2323` | `playbooks/06-wrapper-design.md` |

It is a **dumb consumer**: it builds the request the contract describes, sends it, deserialises the
documented response, and returns it. It does not validate parameters (the server answers 400 with the
reason), retry, page, expand categories, or evaluate opening hours.

## Use

```csharp
// Program.cs
services.AddGeorsClient(o =>
{
    o.RawBaseUrl = "http://10.0.0.242:2322";
    o.ComposedBaseUrl = "http://10.0.0.242:2323";
    o.Timeout = TimeSpan.FromSeconds(30);   // the default
});
```

```csharp
public sealed class PlaceLookup(GeorsRawClient raw, GeorsComposedClient composed)
{
    public Task<GeoJsonFeatureCollection> SearchAsync(string text) =>
        raw.SearchAsync(new GeorsSearchRequest { Q = text, Limit = 5 });

    public Task<ComposedNearbyResponse> PharmaciesNearbyAsync(double lat, double lon, string? cursor = null) =>
        composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = lat, Lon = lon, Radius = 500, Category = "drug store", Page = cursor,
        });

    public Task<ComposedPlaceResponse> CardAsync(string osmType, long osmId) =>
        composed.PlaceAsync(osmType, osmId);
}
```

Every method is `async` and takes a `CancellationToken`. A non-success status throws
`GeorsApiException` (`StatusCode`, `ErrorCode`, `ResponseBody`, `IsRequestError`, `IsServerError`,
`IsBusy`); a success body that does not match the contract throws `GeorsProtocolException`.

Without a container, construct the clients over any `IHttpClientFactory` and a `GeorsClientOptions`.

## Shape

| Type | What it is |
|---|---|
| `GeorsRawClient` | `/search` (+ `/api`), `/reverse`, `/nearest`, `/lookup`, `/contains`, `/status`, `/metrics` |
| `GeorsComposedClient` | `/v1/categories`, `nearby`, `nearest`, `geocode`, `reverse`, `place/{type}/{id}`, `regions`, `search/within`, `batch`, `corridor` |
| `GeoJsonFeatureCollection`, `GeoJsonFeature`, `GeorsPlaceProperties` | the raw GeoJSON envelope, with all 33 place-detail properties |
| `GeorsPlace`, `GeorsAddress` | the composed common place object and its structured address |
| `Composed*Response` | one per composed route, including `next_cursor` and `radius_used_m` |
| `GeorsSearchRequest` … `ComposedCorridorRequest` | the parameters of each route, as nullable properties |

Two clients rather than one because the contract has two `Nearest` operations and two `Reverse`
operations that answer different shapes; naming them `GeorsRawClient.NearestAsync` and
`GeorsComposedClient.NearestAsync` keeps each name exact.

Serialisation is plain `System.Text.Json` with explicit `[JsonPropertyName]` on every member, so the
models do not depend on a naming policy and read correctly with a caller's own options
(`GeorsJson.Options` is optional).

## Tests

```sh
dotnet test                                     # unit tests, fake HttpMessageHandler, fixtures
dotnet build -c Release
```

`Geors.Client.Tests/Fixtures/*.json` are hand-written from the API reference, except
`v1-categories.json`, which is the sidecar's whole catalogue captured from the live service on
2026-12-21. Only the live tests below exercise a real socket; a fixture proves the model reads the
documented shape, not that the server sends it.

The live tests are opt-in and report as **skipped** unless their variable is set:

```sh
GEORS_BASE_URL=http://10.0.0.242:2322 \
GEORS_COMPOSED_BASE_URL=http://10.0.0.242:2323 \
dotnet test --filter FullyQualifiedName~IntegrationTests
```

## Reconciled against the live service (2026-12-21)

The sidecar and the raw API were run against the imported ca/us/fr data and every route this client
covers was called. Three guesses were wrong and are fixed here; the rest were confirmed.

| Was wrong | The live answer | Now |
|---|---|---|
| `/v1/categories` entries read `filters` and `description`, and the envelope had no `count` | `{"count":114,"categories":[{"term":"coffee","tags":["amenity:cafe"],"aliases":["cafe",…]}]}` | `ComposedCategoriesResponse.Count`, `GeorsCategory.Tags`, `GeorsCategory.Aliases` |
| `place.status` was modelled as a string | **no `/v1` route sends `status`** — `open_now` is the only tri-state member | `GeorsPlace.Status` removed; `OpenNow` is the member |
| `/status` `sources[].state.version.mtime` was a `string` | a number: `"mtime": 1797870911` (Unix seconds; the engine stores `Option<u64>`) | `long?` — reading it as a string threw a `GeorsProtocolException` on the first live call |

Confirmed as guessed, with the response that proves it:

- **`/v1/search/within` `bbox`** is `min_lon,min_lat,max_lon,max_lat`, the raw API's form.
- **`/v1/batch`** body `{"requests":[{"op","params"}]}` answers `{"results":[{"ok":true,"result"}|{"ok":false,"error":{"code","message"}}]}`, one entry per request **in request order**; an unknown `op` is a per-item `bad_request`, not an HTTP error.
- **`/v1/reverse`** answers `{address, places}` with the same nine-member address object the place carries; `country_code` is always present (`"ca"`).
- **The cursor** is an opaque base64 string (`MTsxNTkuMDMxNTU4NjMyNjAxNDc7TjszOTQ1Mjk4NjAxOzUwMA` → `1;159.03155863260147;N;3945298601;500`) that goes back as `page` unchanged; page 2 continues strictly beyond page 1's last distance.
- **Category aliases are real**: `drug store` is an alias of `pharmacy` (which expands to `amenity:pharmacy` **and** `healthcare:pharmacy`), so a term is not always a key in the catalogue.
- **Errors** are `{"error":{"code","message"}}`: 400 `bad_request` for an unknown category (the message names the category and points at `/v1/categories`), 404 `not_found` for an unknown place.
- **`/v1/regions`** answers `{regions:[{layer,name,country_code}]}` district → country, five entries for a downtown Vancouver point.

## Independent QA review — the four minor findings, and what changed

`QA-REVIEW-2026-12-21.md` found no blocking or major defect and recorded four minor ones. All four are
fixed here, in the same commit as the contract reconciliation above.

| # | The finding | What changed |
|---|---|---|
| M1 | The configured `Timeout` did not bound the response body: requests go out with `ResponseHeadersRead`, so `HttpClient.Timeout` stops at the headers, and QA measured a 1 s timeout returning after 5021 ms when the body stalled. | `GeorsHttp.SendAsync` links the client's own `Timeout` into the body read, so one deadline covers headers **and** body. Its expiry surfaces as `TaskCanceledException` with an inner `TimeoutException` (what the framework itself does); a caller's own token still cancels as a plain cancellation. Two tests reproduce QA's probe, one per path. |
| M2 | Four methods carried a `Get` prefix where playbook 06 names the operations without one (`Status`, `Metrics`, `Categories`, `Regions`), so code written from the playbook would not find them. | Renamed to `StatusAsync`, `MetricsAsync`, `CategoriesAsync`, `RegionsAsync`. No `Get` prefix remains on any operation, so every name in playbook 06's list now matches. |
| M3 | An explicit JSON `null` in an array member left a null where the type says non-null, so `.Count`/`foreach` threw an `NullReferenceException` from a member that promised otherwise. | `GeorsListConverter<T>` reads a null array as an empty list and drops a null element. It is applied to every member the contract says is an array (`features`, `partitions`, and each `/v1` result/places/regions/categories/tags/aliases list), which are now non-nullable `List<T>`. Members where absence carries meaning stay nullable: `/status` `sources` (no registry), and a source's `countries` and `partitions` (not set for that source). |
| M4 | Eight of the ten composed routes had no live test, so they would first meet a real response in a consumer. | Live tests now cover **all ten** composed routes — `categories`, `nearby` (including cursor paging and a category term), `nearest`, `geocode`, `reverse`, `place`, `regions`, `search/within`, `batch` and `corridor` — plus the three raw ones and both error envelopes. 17 opt-in live facts, reported as skipped when their variable is unset. |

The review's two "informational" silences — the `/v1/categories` object shape and the `bbox` order — are
the first two entries of the reconciliation table above, both resolved against the live service rather
than guessed.

## Assumptions where the contract is silent

These are the places `06-wrapper-design.md` does not pin down, and what this client does about them.
Items 1 and 2 were resolved against the live service (see the table above); the rest remain the
reading the contract gave.

1. **`/v1/categories` shape.** ~~The contract says "list of supported plain-language terms and the OSM tag
   filters each expands to" without giving an object.~~ **Resolved live:** the envelope is
   `{"count":n,"categories":[…]}` and an entry is `{"term","tags","aliases"}` — `tags` is the
   `osm_key:value` list, `aliases` the other words the term accepts (always present, possibly empty).
   There is no `description` member. Note `drug store` is an *alias* of `pharmacy`, not a term.
2. **The `place.status` member.** **Resolved live:** no `/v1` route sends it. The example in the contract
   was an annotation, not a field, and a model member for it read `null` forever, so it is gone.
   `OpenNow` (`bool?`) is the tri-state and the member to code against.
3. **`/v1/search/within` bounding box.** Listed only as "`bbox`". Sent in the raw API's form,
   `bbox=min_lon,min_lat,max_lon,max_lat`. **Confirmed live:** that is the form the sidecar parses.
4. **`/v1/search/within` parameter names.** `state`, `country`, `q`, `category`, `page` are taken
   literally from the table. **Confirmed live:** the sidecar accepts `state` as either a name
   (`British Columbia`) or a postal code (`BC`), and applies it as a filter — every result came back
   with that state in its address.
5. **`/v1/batch` `params`.** **Confirmed live:** free-form, echoed back per operation — `geocode` returns
   `{results:[…]}`, `reverse` returns `{address, places}`, and the response's `result` stays a
   `JsonElement` for that reason.
6. **`/v1/reverse` address object.** **Confirmed live:** the same `GeorsAddress` the place object carries
   (housenumber, street, unit, city, county, state, postcode, country, country_code), nulls explicit.
7. **`/v1/place/{osm_type}/{osm_id}` envelope.** The table says "Returns `{place: place}`", so the
   response object is returned rather than the bare place, and a 404 surfaces as a `GeorsApiException`
   with code `not_found`.
8. **`/v1/nearest` `radius_used_m`.** Documented as "the radius the sidecar used"; the client reports it
   as-is and makes no attempt to interpret whether it exceeded the request's `max_radius`.
9. **`page` as the cursor.** **Confirmed live:** the parameter takes the previous response's
   `next_cursor` unchanged, and page 2 continues beyond page 1's last distance.
10. **`/v1/corridor` polyline order.** `lat,lon;lat,lon;…` is latitude-first, unlike everything else in
    the API. `GeorsPolyline.Format` takes `GeoPosition` (lon, lat, GeoJSON order) and writes latitude
    first, so the reversal happens in one place. **Confirmed live:** a two-point polyline returns places
    deduplicated by OSM id, sorted by distance to the line.
