using System.Text.Json;
using Geors.Client.Composed;

namespace Geors.Client;

/// <summary>
/// A typed, dumb client of the raw geors HTTP API (<c>/search</c>, <c>/reverse</c>, <c>/nearest</c>,
/// <c>/lookup</c>, <c>/contains</c>, <c>/status</c>, <c>/metrics</c>). It builds the request, sends it,
/// and returns the documented response object — no validation, no ranking, no interpretation.
/// </summary>
/// <remarks>
/// Every method honours the caller's <see cref="CancellationToken"/>. A non-success status becomes a
/// <see cref="GeorsApiException"/>; a success status with a body that does not match the contract becomes
/// a <see cref="GeorsProtocolException"/>.
/// </remarks>
public sealed class GeorsRawClient
{
    private readonly IHttpClientFactory _httpClientFactory;
    private readonly GeorsClientOptions _options;

    /// <summary>Creates the client over an HTTP client factory.</summary>
    /// <param name="httpClientFactory">Factory used to create the named raw HTTP client.</param>
    /// <param name="options">Base URLs and timeout.</param>
    public GeorsRawClient(IHttpClientFactory httpClientFactory, Microsoft.Extensions.Options.IOptions<GeorsClientOptions> options)
    {
        ArgumentNullException.ThrowIfNull(httpClientFactory);
        ArgumentNullException.ThrowIfNull(options);
        _httpClientFactory = httpClientFactory;
        _options = options.Value;
    }

    /// <summary>Creates the client over an HTTP client factory, without the options abstraction.</summary>
    /// <param name="httpClientFactory">Factory used to create the named raw HTTP client.</param>
    /// <param name="options">Base URLs and timeout.</param>
    public GeorsRawClient(IHttpClientFactory httpClientFactory, GeorsClientOptions options)
    {
        ArgumentNullException.ThrowIfNull(httpClientFactory);
        ArgumentNullException.ThrowIfNull(options);
        _httpClientFactory = httpClientFactory;
        _options = options;
    }

    /// <summary>
    /// <c>GET /search</c> — forward geocode, filtered or spatial search. A query that matches nothing is an
    /// empty feature list, not an error.
    /// </summary>
    /// <param name="request">The query parameters.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The GeoJSON feature collection.</returns>
    /// <exception cref="GeorsApiException">The API answered a non-success status.</exception>
    public Task<GeoJson.GeoJsonFeatureCollection> SearchAsync(
        Raw.GeorsSearchRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .Add("q", request.Q)
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .AddDouble("radius", request.Radius)
            .Add("bbox", request.Bbox?.ToString())
            .AddCsv("country", request.Country)
            .AddCsv("layers", request.Layers?.Select(GeorsParameters.ToParameter))
            .AddRepeated("osm_tag", request.OsmTag)
            .AddInt("limit", request.Limit)
            .Add("lang", request.Lang)
            .AddBool("autocomplete", request.Autocomplete)
            .Add("geometry", request.Geometry?.ToParameter());

        return Get<GeoJson.GeoJsonFeatureCollection>("/search" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /api</c> — the Photon-compatible alias of <c>/search</c>, same handler and same parameters.
    /// </summary>
    /// <param name="request">The query parameters.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The GeoJSON feature collection.</returns>
    public Task<GeoJson.GeoJsonFeatureCollection> SearchCompatAsync(
        Raw.GeorsSearchRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .Add("q", request.Q)
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .AddDouble("radius", request.Radius)
            .Add("bbox", request.Bbox?.ToString())
            .AddCsv("country", request.Country)
            .AddCsv("layers", request.Layers?.Select(GeorsParameters.ToParameter))
            .AddRepeated("osm_tag", request.OsmTag)
            .AddInt("limit", request.Limit)
            .Add("lang", request.Lang)
            .AddBool("autocomplete", request.Autocomplete)
            .Add("geometry", request.Geometry?.ToParameter());

        return Get<GeoJson.GeoJsonFeatureCollection>("/api" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /reverse</c> — what is at a point, ascending by distance, from the address-like layer set.
    /// </summary>
    /// <param name="request">The query parameters; both coordinates are required by the server.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The GeoJSON feature collection.</returns>
    public Task<GeoJson.GeoJsonFeatureCollection> ReverseAsync(
        Raw.GeorsReverseRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .AddDouble("radius", request.Radius)
            .AddInt("limit", request.Limit)
            .AddCsv("layers", request.Layers?.Select(GeorsParameters.ToParameter))
            .AddCsv("country", request.Country)
            .AddRepeated("osm_tag", request.OsmTag)
            .Add("lang", request.Lang)
            .Add("geometry", request.Geometry?.ToParameter());

        return Get<GeoJson.GeoJsonFeatureCollection>("/reverse" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /nearest</c> — exactly the k nearest places, ascending by distance, with no text query.
    /// </summary>
    /// <param name="request">The query parameters; both coordinates are required by the server.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The GeoJSON feature collection, with <c>distance</c> on every feature.</returns>
    public Task<GeoJson.GeoJsonFeatureCollection> NearestAsync(
        Raw.GeorsNearestRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .AddInt("limit", request.Limit)
            .AddDouble("radius", request.Radius)
            .AddCsv("layers", request.Layers?.Select(GeorsParameters.ToParameter))
            .AddCsv("country", request.Country)
            .AddRepeated("osm_tag", request.OsmTag)
            .Add("lang", request.Lang)
            .Add("geometry", request.Geometry?.ToParameter());

        return Get<GeoJson.GeoJsonFeatureCollection>("/nearest" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /lookup</c> — places by OSM id, in request order, with unknown ids silently skipped.
    /// </summary>
    /// <param name="request">The ids to fetch.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The GeoJSON feature collection, which may be shorter than the id list.</returns>
    public Task<GeoJson.GeoJsonFeatureCollection> LookupAsync(
        Raw.GeorsLookupRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .AddCsv("osm_ids", request.OsmIds)
            .AddCsv("country", request.Country)
            .Add("lang", request.Lang)
            .Add("geometry", request.Geometry?.ToParameter());

        return Get<GeoJson.GeoJsonFeatureCollection>("/lookup" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /contains</c> — the administrative areas containing a point, most specific first. The first
    /// call for a country builds an index and can take seconds.
    /// </summary>
    /// <param name="request">The query parameters; both coordinates are required by the server.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The GeoJSON feature collection.</returns>
    public Task<GeoJson.GeoJsonFeatureCollection> ContainsAsync(
        Raw.GeorsContainsRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .AddCsv("layers", request.Layers?.Select(GeorsParameters.ToParameter))
            .AddCsv("country", request.Country)
            .Add("lang", request.Lang)
            .Add("geometry", request.Geometry?.ToParameter());

        return Get<GeoJson.GeoJsonFeatureCollection>("/contains" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /status</c> — what the server has loaded: partitions, generation, source state. This is the
    /// health probe; there is no <c>/health</c>.
    /// </summary>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The status document.</returns>
    public Task<Raw.GeorsStatusResponse> GetStatusAsync(CancellationToken cancellationToken = default) =>
        Get<Raw.GeorsStatusResponse>("/status", cancellationToken);

    /// <summary>
    /// <c>GET /metrics</c> — Prometheus text exposition format 0.0.4, returned unparsed.
    /// </summary>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The metrics text.</returns>
    public Task<string> GetMetricsAsync(CancellationToken cancellationToken = default) =>
        GeorsHttp.GetTextAsync(
            _httpClientFactory,
            GeorsServiceCollectionExtensions.RawHttpClientName,
            Route("/metrics"),
            cancellationToken);

    private Task<T> Get<T>(string pathAndQuery, CancellationToken cancellationToken) =>
        GeorsHttp.GetJsonAsync<T>(
            _httpClientFactory,
            GeorsServiceCollectionExtensions.RawHttpClientName,
            Route(pathAndQuery),
            cancellationToken);

    private Uri Route(string pathAndQuery) => GeorsUri.Combine(_options.GetRawBaseUri(), pathAndQuery);
}
