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

`Geors.Client.Tests/Fixtures/*.json` are hand-written from the API reference, not captured: the server
was not serving when this was written, so nothing here has been exercised over HTTP.

The live tests are opt-in and report as **skipped** unless their variable is set:

```sh
GEORS_BASE_URL=http://10.0.0.242:2322 \
GEORS_COMPOSED_BASE_URL=http://10.0.0.242:2323 \
dotnet test --filter FullyQualifiedName~IntegrationTests
```

## Assumptions where the contract is silent

These are the places `06-wrapper-design.md` does not pin down, and what this client does about them.
If the sidecar is built differently, these are the breakages to look at first.

1. **`/v1/categories` shape.** The contract says "list of supported plain-language terms and the OSM tag
   filters each expands to" without giving an object. Modelled as
   `{"categories":[{"term":"coffee","filters":["amenity:cafe"],"description":"…"}]}`, with `filters` the
   OSM filter list and `description` optional. A bare top-level array, or `tags`/`osm_tags` instead of
   `filters`, would not deserialise.
2. **The `place.status` member.** The contract's example place object contains
   `"status": "open_now is true|false|null (null = hours absent or unparseable)"`, which reads as an
   annotation rather than a field. It is surfaced verbatim as `GeorsPlace.Status` (string, usually
   null). `OpenNow` (`bool?`) is the tri-state and the member to code against.
3. **`/v1/search/within` bounding box.** Listed only as "`bbox`". Sent in the raw API's form,
   `bbox=min_lon,min_lat,max_lon,max_lat`. If the sidecar expects named `min_lon`/`min_lat`/… parameters,
   this is the one place to change.
4. **`/v1/search/within` parameter names.** `state`, `country`, `q`, `category`, `page` are taken
   literally from the table; there is no documented way to ask for a state by code rather than name, so
   `state` is passed as text.
5. **`/v1/batch` `params`.** The contract gives each operation's parameters only as `{...}`, so they are
   passed as a free-form `JsonObject` and the request body goes to the wire unchanged. The response's
   `result` is left as a `JsonElement` for the same reason: `geocode`, `reverse`, `detail` and `nearby`
   each return a different object.
6. **`/v1/reverse` address object.** Shown as `{...structured...}`; modelled as the same `GeorsAddress`
   the place object carries (housenumber, street, unit, city, county, state, postcode, country,
   country_code).
7. **`/v1/place/{osm_type}/{osm_id}` envelope.** The table says "Returns `{place: place}`", so the
   response object is returned rather than the bare place, and a 404 surfaces as a `GeorsApiException`
   with code `not_found`.
8. **`/v1/nearest` `radius_used_m`.** Documented as "the radius the sidecar used"; the client reports it
   as-is and makes no attempt to interpret whether it exceeded the request's `max_radius`.
9. **`page` as the cursor.** The contract calls the parameter a "`page` cursor (opaque, from previous
   response)", so the previous response's `next_cursor` is sent as `page` unchanged.
10. **`/v1/corridor` polyline order.** `lat,lon;lat,lon;…` is latitude-first, unlike everything else in
    the API. `GeorsPolyline.Format` takes `GeoPosition` (lon, lat, GeoJSON order) and writes latitude
    first, so the reversal happens in one place.
