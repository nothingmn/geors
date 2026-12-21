using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using Geors.Client.GeoJson;

namespace Geors.Client.Composed;

/// <summary>
/// Parameters of <c>GET /v1/nearby</c>: places within <see cref="Radius"/> of a point, optionally
/// narrowed to a category and to what is open now, sorted by distance ascending.
/// </summary>
public sealed class ComposedNearbyRequest
{
    /// <summary>Latitude of the centre. Required.</summary>
    public double? Lat { get; set; }

    /// <summary>Longitude of the centre. Required.</summary>
    public double? Lon { get; set; }

    /// <summary>Radius in metres, at most 5000. Required.</summary>
    public double? Radius { get; set; }

    /// <summary>A plain-language term from <c>/v1/categories</c>, or a raw <c>osm_key:value</c> filter.</summary>
    public string? Category { get; set; }

    /// <summary>Keep only places definitely open now (server default false).</summary>
    public bool? OpenNow { get; set; }

    /// <summary>Maximum results, <c>1..=100</c> (server default 20).</summary>
    public int? Limit { get; set; }

    /// <summary>The opaque <c>next_cursor</c> from the previous response.</summary>
    public string? Page { get; set; }
}

/// <summary>
/// Parameters of <c>GET /v1/nearest</c>: the nearest branches of a brand or category. The sidecar expands
/// the radius itself until it has enough results.
/// </summary>
public sealed class ComposedNearestRequest
{
    /// <summary>Latitude of the centre. Required.</summary>
    public double? Lat { get; set; }

    /// <summary>Longitude of the centre. Required.</summary>
    public double? Lon { get; set; }

    /// <summary>The brand or category term to look for. Required.</summary>
    public string? Of { get; set; }

    /// <summary>How to read <see cref="Of"/> (server default <see cref="GeorsNearestKind.Any"/>).</summary>
    public GeorsNearestKind? Kind { get; set; }

    /// <summary>How many places to return, <c>1..=20</c> (server default 3).</summary>
    public int? Count { get; set; }

    /// <summary>Starting radius in metres (server default 20000).</summary>
    public double? MaxRadius { get; set; }

    /// <summary>Keep only places definitely open now.</summary>
    public bool? OpenNow { get; set; }
}

/// <summary>Parameters of <c>GET /v1/geocode</c>: forward geocoding as flat address rows.</summary>
public sealed class ComposedGeocodeRequest
{
    /// <summary>The address or place text. Required.</summary>
    public string? Q { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country code to restrict to.</summary>
    public string? Country { get; set; }

    /// <summary>Latitude of a point to bias ranking towards.</summary>
    public double? NearLat { get; set; }

    /// <summary>Longitude of a point to bias ranking towards.</summary>
    public double? NearLon { get; set; }

    /// <summary>Maximum results, <c>1..=20</c> (server default 1).</summary>
    public int? Limit { get; set; }
}

/// <summary>Parameters of <c>GET /v1/reverse</c>: the best address for a point plus nearby named places.</summary>
public sealed class ComposedReverseRequest
{
    /// <summary>Latitude. Required.</summary>
    public double? Lat { get; set; }

    /// <summary>Longitude. Required.</summary>
    public double? Lon { get; set; }

    /// <summary>Radius in metres (server default 1000).</summary>
    public double? Radius { get; set; }
}

/// <summary>
/// Parameters of <c>GET /v1/search/within</c>: a text or category search restricted to a state or
/// country — the province/state filter the raw API does not have.
/// </summary>
public sealed class ComposedSearchWithinRequest
{
    /// <summary>Free text. One of <see cref="Q"/> and <see cref="Category"/> is required.</summary>
    public string? Q { get; set; }

    /// <summary>A category term or raw <c>osm_key:value</c> filter.</summary>
    public string? Category { get; set; }

    /// <summary>State or province name to restrict to.</summary>
    public string? State { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country code to restrict to (instead of, or with, <see cref="State"/>).</summary>
    public string? Country { get; set; }

    /// <summary>Latitude of the spatial window centre.</summary>
    public double? Lat { get; set; }

    /// <summary>Longitude of the spatial window centre.</summary>
    public double? Lon { get; set; }

    /// <summary>Radius in metres around the point.</summary>
    public double? Radius { get; set; }

    /// <summary>Bounding box, as an alternative to the point and radius.</summary>
    public GeorsBoundingBox? Bbox { get; set; }

    /// <summary>Keep only places definitely open now.</summary>
    public bool? OpenNow { get; set; }

    /// <summary>Maximum results, <c>1..=100</c> (server default 20).</summary>
    public int? Limit { get; set; }

    /// <summary>The opaque <c>next_cursor</c> from the previous response.</summary>
    public string? Page { get; set; }
}

/// <summary>
/// Body of <c>POST /v1/batch</c>: up to 50 requests executed by the sidecar, with at most eight upstream
/// calls in flight. Results come back in request order.
/// </summary>
public sealed class ComposedBatchRequest
{
    /// <summary>The requests to run. Contract maximum 50.</summary>
    [JsonPropertyName("requests")]
    public List<ComposedBatchRequestItem> Requests { get; set; } = new();
}

/// <summary>One entry of a batch: an operation name and that operation's own parameters.</summary>
public sealed class ComposedBatchRequestItem
{
    /// <summary>Creates an empty entry.</summary>
    public ComposedBatchRequestItem()
    {
    }

    /// <summary>Creates an entry for one operation.</summary>
    /// <param name="op">One of <c>geocode</c>, <c>reverse</c>, <c>detail</c> or <c>nearby</c>.</param>
    /// <param name="parameters">The operation's parameters, as the same query parameters its own route takes.</param>
    public ComposedBatchRequestItem(string op, JsonObject? parameters = null)
    {
        Op = op;
        Params = parameters;
    }

    /// <summary>One of <c>geocode</c>, <c>reverse</c>, <c>detail</c> or <c>nearby</c>.</summary>
    [JsonPropertyName("op")]
    public string? Op { get; set; }

    /// <summary>
    /// The operation's parameters as a free-form object, passed to the wire unchanged because the
    /// contract does not define a typed shape per operation.
    /// </summary>
    [JsonPropertyName("params")]
    public JsonObject? Params { get; set; }
}

/// <summary>Parameters of <c>GET /v1/corridor</c>: what is along a route.</summary>
public sealed class ComposedCorridorRequest
{
    /// <summary>
    /// The route as <c>lat,lon;lat,lon;...</c> — latitude first, unlike GeoJSON — at most 100 points.
    /// Required. Build it with <see cref="GeorsPolyline.Format"/>.
    /// </summary>
    public string? Polyline { get; set; }

    /// <summary>Corridor width in metres, at most 2000 (server default 200).</summary>
    public double? Width { get; set; }

    /// <summary>A category term or raw <c>osm_key:value</c> filter.</summary>
    public string? Category { get; set; }

    /// <summary>Keep only places definitely open now.</summary>
    public bool? OpenNow { get; set; }

    /// <summary>Maximum results (server default 50).</summary>
    public int? Limit { get; set; }
}

/// <summary>Formats geo positions for the composed API's polyline parameter.</summary>
public static class GeorsPolyline
{
    /// <summary>
    /// Renders positions as <c>lat,lon;lat,lon;...</c>, the form <c>/v1/corridor</c> takes. Note the
    /// latitude-first order: this is not GeoJSON order.
    /// </summary>
    /// <param name="points">The points along the route, in order.</param>
    /// <returns>The polyline text.</returns>
    /// <exception cref="ArgumentNullException"><paramref name="points"/> is null.</exception>
    public static string Format(IEnumerable<GeoPosition> points)
    {
        ArgumentNullException.ThrowIfNull(points);
        return string.Join(";", points.Select(p => p.ToLatLonString()));
    }
}
