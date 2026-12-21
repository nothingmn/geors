using System.Text.Json;
using System.Text.Json.Serialization;

namespace Geors.Client.Composed;

/// <summary>The error object the composed API returns as <c>{"error":{...}}</c>.</summary>
public sealed class ComposedError
{
    /// <summary>One of <c>bad_request</c>, <c>not_found</c>, <c>upstream_error</c> or <c>busy</c>.</summary>
    [JsonPropertyName("code")]
    public string? Code { get; set; }

    /// <summary>The human-readable reason.</summary>
    [JsonPropertyName("message")]
    public string? Message { get; set; }
}

/// <summary>Response of <c>GET /v1/categories</c>: the plain-language terms the sidecar understands.</summary>
public sealed class ComposedCategoriesResponse
{
    /// <summary>How many terms the catalogue holds — the length of <see cref="Categories"/>.</summary>
    [JsonPropertyName("count")]
    public int? Count { get; set; }

    /// <summary>The supported terms.</summary>
    [JsonPropertyName("categories")]
    [JsonConverter(typeof(GeorsListConverter<GeorsCategory>))]
    public List<GeorsCategory> Categories { get; set; } = new();
}

/// <summary>One plain-language category term and the OSM tag filters it expands to.</summary>
public sealed class GeorsCategory
{
    /// <summary>The term as it is passed in <c>category</c>, e.g. <c>drug store</c>.</summary>
    [JsonPropertyName("term")]
    public string? Term { get; set; }

    /// <summary>The <c>osm_key:value</c> filters the term expands to, e.g. <c>["amenity:pharmacy"]</c>.</summary>
    [JsonPropertyName("tags")]
    [JsonConverter(typeof(GeorsListConverter<string>))]
    public List<string> Tags { get; set; } = new();

    /// <summary>
    /// The other words the sidecar accepts for this term, e.g. <c>["pharmacy", "chemist"]</c>. Always
    /// present; an empty list means the term has no aliases.
    /// </summary>
    [JsonPropertyName("aliases")]
    [JsonConverter(typeof(GeorsListConverter<string>))]
    public List<string> Aliases { get; set; } = new();
}

/// <summary>
/// Response of <c>GET /v1/nearby</c>: places within a radius of a point, sorted by distance ascending,
/// with an opaque cursor for the next page.
/// </summary>
public sealed class ComposedNearbyResponse
{
    /// <summary>The places on this page.</summary>
    [JsonPropertyName("results")]
    [JsonConverter(typeof(GeorsListConverter<GeorsPlace>))]
    public List<GeorsPlace> Results { get; set; } = new();

    /// <summary>Opaque cursor for the next page, passed back as <c>page</c>. Null on the last page.</summary>
    [JsonPropertyName("next_cursor")]
    public string? NextCursor { get; set; }

    /// <summary>How many places this page carries.</summary>
    [JsonPropertyName("total_returned")]
    public int? TotalReturned { get; set; }
}

/// <summary>
/// Response of <c>GET /v1/nearest</c>: the nearest branches of a brand or category, sorted by distance.
/// </summary>
public sealed class ComposedNearestResponse
{
    /// <summary>The places found, nearest first.</summary>
    [JsonPropertyName("results")]
    [JsonConverter(typeof(GeorsListConverter<GeorsPlace>))]
    public List<GeorsPlace> Results { get; set; } = new();

    /// <summary>
    /// The radius the sidecar actually used, in metres. It expands the radius itself until it has enough
    /// results, so this reports what the successful attempt used.
    /// </summary>
    [JsonPropertyName("radius_used_m")]
    public double? RadiusUsedM { get; set; }
}

/// <summary>Response of <c>GET /v1/geocode</c>: forward geocoding as flat address rows.</summary>
public sealed class ComposedGeocodeResponse
{
    /// <summary>The matches, best first.</summary>
    [JsonPropertyName("results")]
    [JsonConverter(typeof(GeorsListConverter<GeorsGeocodeResult>))]
    public List<GeorsGeocodeResult> Results { get; set; } = new();
}

/// <summary>One forward-geocoding match: a formatted address plus its components and coordinates.</summary>
public sealed class GeorsGeocodeResult
{
    /// <summary>The address as one readable line.</summary>
    [JsonPropertyName("formatted_address")]
    public string? FormattedAddress { get; set; }

    /// <summary>House number as text.</summary>
    [JsonPropertyName("housenumber")]
    public string? Housenumber { get; set; }

    /// <summary>Street name.</summary>
    [JsonPropertyName("street")]
    public string? Street { get; set; }

    /// <summary>City or municipality.</summary>
    [JsonPropertyName("city")]
    public string? City { get; set; }

    /// <summary>County or regional district.</summary>
    [JsonPropertyName("county")]
    public string? County { get; set; }

    /// <summary>State or province.</summary>
    [JsonPropertyName("state")]
    public string? State { get; set; }

    /// <summary>Postal code as text.</summary>
    [JsonPropertyName("postcode")]
    public string? Postcode { get; set; }

    /// <summary>Country name.</summary>
    [JsonPropertyName("country")]
    public string? Country { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country code.</summary>
    [JsonPropertyName("country_code")]
    public string? CountryCode { get; set; }

    /// <summary>Latitude of the match.</summary>
    [JsonPropertyName("lat")]
    public double? Lat { get; set; }

    /// <summary>Longitude of the match.</summary>
    [JsonPropertyName("lon")]
    public double? Lon { get; set; }

    /// <summary>The layer name of the match, e.g. <c>house</c>.</summary>
    [JsonPropertyName("type")]
    public string? Type { get; set; }

    /// <summary>Static importance in <c>[0, 1]</c>.</summary>
    [JsonPropertyName("importance")]
    public double? Importance { get; set; }

    /// <summary>Ranking score, comparable only within one response.</summary>
    [JsonPropertyName("score")]
    public double? Score { get; set; }

    /// <summary><c>N</c>, <c>W</c> or <c>R</c>.</summary>
    [JsonPropertyName("osm_type")]
    public string? OsmType { get; set; }

    /// <summary>The object's OSM id.</summary>
    [JsonPropertyName("osm_id")]
    public long? OsmId { get; set; }
}

/// <summary>
/// Response of <c>GET /v1/reverse</c>: the best structured address for the point, plus the nearby named
/// places.
/// </summary>
public sealed class ComposedReverseResponse
{
    /// <summary>The best address found. Null when nothing address-like was within the radius.</summary>
    [JsonPropertyName("address")]
    public GeorsAddress? Address { get; set; }

    /// <summary>The nearby named places.</summary>
    [JsonPropertyName("places")]
    [JsonConverter(typeof(GeorsListConverter<GeorsPlace>))]
    public List<GeorsPlace> Places { get; set; } = new();
}

/// <summary>Response of <c>GET /v1/place/{osm_type}/{osm_id}</c>.</summary>
public sealed class ComposedPlaceResponse
{
    /// <summary>The place. The route answers 404 rather than a null place when the id is unknown.</summary>
    [JsonPropertyName("place")]
    public GeorsPlace? Place { get; set; }
}

/// <summary>Response of <c>GET /v1/regions</c>: the administrative areas containing a point.</summary>
public sealed class ComposedRegionsResponse
{
    /// <summary>The regions, most specific first (district through country).</summary>
    [JsonPropertyName("regions")]
    [JsonConverter(typeof(GeorsListConverter<GeorsRegion>))]
    public List<GeorsRegion> Regions { get; set; } = new();
}

/// <summary>One administrative area containing a point.</summary>
public sealed class GeorsRegion
{
    /// <summary>The layer name: <c>district</c>, <c>city</c>, <c>county</c>, <c>state</c> or <c>country</c>.</summary>
    [JsonPropertyName("layer")]
    public string? Layer { get; set; }

    /// <summary>The localised name of the area.</summary>
    [JsonPropertyName("name")]
    public string? Name { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country code of the area.</summary>
    [JsonPropertyName("country_code")]
    public string? CountryCode { get; set; }
}

/// <summary>
/// Response of <c>GET /v1/search/within</c>: a text or category search constrained to a state or country
/// and to a spatial window, with the same paging cursor as <c>/v1/nearby</c>.
/// </summary>
public sealed class ComposedSearchWithinResponse
{
    /// <summary>The places on this page.</summary>
    [JsonPropertyName("results")]
    [JsonConverter(typeof(GeorsListConverter<GeorsPlace>))]
    public List<GeorsPlace> Results { get; set; } = new();

    /// <summary>Opaque cursor for the next page, passed back as <c>page</c>. Null on the last page.</summary>
    [JsonPropertyName("next_cursor")]
    public string? NextCursor { get; set; }
}

/// <summary>Response of <c>POST /v1/batch</c>: one result per request, in request order.</summary>
public sealed class ComposedBatchResponse
{
    /// <summary>One entry per request, same order as the request list.</summary>
    [JsonPropertyName("results")]
    [JsonConverter(typeof(GeorsListConverter<ComposedBatchResult>))]
    public List<ComposedBatchResult> Results { get; set; } = new();
}

/// <summary>The outcome of one batched request: either <see cref="Result"/> or <see cref="Error"/>.</summary>
public sealed class ComposedBatchResult
{
    /// <summary>True when this entry carries a <see cref="Result"/>.</summary>
    [JsonPropertyName("ok")]
    public bool Ok { get; set; }

    /// <summary>
    /// The operation's own response object, left unparsed because its shape depends on the operation:
    /// <c>geocode</c> returns the geocode response, <c>reverse</c> the reverse response, <c>detail</c> the
    /// place response and <c>nearby</c> the nearby response.
    /// </summary>
    [JsonPropertyName("result")]
    public JsonElement? Result { get; set; }

    /// <summary>The failure, when <see cref="Ok"/> is false.</summary>
    [JsonPropertyName("error")]
    public ComposedError? Error { get; set; }
}

/// <summary>Response of <c>GET /v1/corridor</c>: places along a polyline.</summary>
public sealed class ComposedCorridorResponse
{
    /// <summary>The places, deduplicated by OSM id and sorted by distance to the polyline.</summary>
    [JsonPropertyName("results")]
    [JsonConverter(typeof(GeorsListConverter<GeorsPlace>))]
    public List<GeorsPlace> Results { get; set; } = new();
}
