using Geors.Client.Composed;
using Microsoft.Extensions.Options;

namespace Geors.Client;

/// <summary>
/// A typed, dumb client of the composed <c>/v1</c> sidecar API (categories, nearby, nearest, geocode,
/// reverse, place, regions, search within, batch, corridor). It builds the request, sends it, and returns
/// the documented response object, including the paging cursor — no paging loop, no category expansion,
/// no open-now evaluation.
/// </summary>
/// <remarks>
/// Every method honours the caller's <see cref="CancellationToken"/>. A non-success status becomes a
/// <see cref="GeorsApiException"/> carrying the composed <c>code</c> when the body had one; a success
/// status with a body that does not match the contract becomes a <see cref="GeorsProtocolException"/>.
/// </remarks>
public sealed class GeorsComposedClient
{
    private readonly IHttpClientFactory _httpClientFactory;
    private readonly GeorsClientOptions _options;

    /// <summary>Creates the client over an HTTP client factory.</summary>
    /// <param name="httpClientFactory">Factory used to create the named composed HTTP client.</param>
    /// <param name="options">Base URLs and timeout.</param>
    public GeorsComposedClient(IHttpClientFactory httpClientFactory, IOptions<GeorsClientOptions> options)
    {
        ArgumentNullException.ThrowIfNull(httpClientFactory);
        ArgumentNullException.ThrowIfNull(options);
        _httpClientFactory = httpClientFactory;
        _options = options.Value;
    }

    /// <summary>Creates the client over an HTTP client factory, without the options abstraction.</summary>
    /// <param name="httpClientFactory">Factory used to create the named composed HTTP client.</param>
    /// <param name="options">Base URLs and timeout.</param>
    public GeorsComposedClient(IHttpClientFactory httpClientFactory, GeorsClientOptions options)
    {
        ArgumentNullException.ThrowIfNull(httpClientFactory);
        ArgumentNullException.ThrowIfNull(options);
        _httpClientFactory = httpClientFactory;
        _options = options;
    }

    /// <summary>
    /// <c>GET /v1/categories</c> — the plain-language terms the sidecar understands and the OSM tag
    /// filters each expands to.
    /// </summary>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The supported terms.</returns>
    public Task<ComposedCategoriesResponse> GetCategoriesAsync(CancellationToken cancellationToken = default) =>
        Get<ComposedCategoriesResponse>("/v1/categories", cancellationToken);

    /// <summary>
    /// <c>GET /v1/nearby</c> — places within a radius, sorted by distance ascending, with a cursor for the
    /// next page.
    /// </summary>
    /// <param name="request">The query parameters.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The page of places plus <c>next_cursor</c>.</returns>
    public Task<ComposedNearbyResponse> NearbyAsync(
        ComposedNearbyRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .AddDouble("radius", request.Radius)
            .Add("category", request.Category)
            .AddBool("open_now", request.OpenNow)
            .AddInt("limit", request.Limit)
            .Add("page", request.Page);

        return Get<ComposedNearbyResponse>("/v1/nearby" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /v1/nearest</c> — the nearest branches of a brand or category, sorted by distance. The
    /// sidecar expands the radius itself and reports what it used in <c>radius_used_m</c>.
    /// </summary>
    /// <param name="request">The query parameters.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The places plus the radius the sidecar used.</returns>
    public Task<ComposedNearestResponse> NearestAsync(
        ComposedNearestRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .Add("of", request.Of)
            .Add("kind", request.Kind?.ToParameter())
            .AddInt("count", request.Count)
            .AddDouble("max_radius", request.MaxRadius)
            .AddBool("open_now", request.OpenNow);

        return Get<ComposedNearestResponse>("/v1/nearest" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /v1/geocode</c> — forward geocoding as flat address rows.
    /// </summary>
    /// <param name="request">The query parameters.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The matches, best first.</returns>
    public Task<ComposedGeocodeResponse> GeocodeAsync(
        ComposedGeocodeRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .Add("q", request.Q)
            .Add("country", request.Country)
            .AddDouble("near_lat", request.NearLat)
            .AddDouble("near_lon", request.NearLon)
            .AddInt("limit", request.Limit);

        return Get<ComposedGeocodeResponse>("/v1/geocode" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /v1/reverse</c> — the best structured address for a point plus the nearby named places.
    /// </summary>
    /// <param name="request">The query parameters.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The address and the nearby places.</returns>
    public Task<ComposedReverseResponse> ReverseAddressAsync(
        ComposedReverseRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .AddDouble("radius", request.Radius);

        return Get<ComposedReverseResponse>("/v1/reverse" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /v1/place/{osm_type}/{osm_id}</c> — one place's business card. Answers 404 for an unknown
    /// id, which surfaces as a <see cref="GeorsApiException"/> with code <c>not_found</c>.
    /// </summary>
    /// <param name="osmType"><c>N</c>, <c>W</c> or <c>R</c>.</param>
    /// <param name="osmId">The object's OSM id.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The place.</returns>
    /// <exception cref="ArgumentException"><paramref name="osmType"/> is null or blank.</exception>
    public Task<ComposedPlaceResponse> PlaceAsync(
        string osmType,
        long osmId,
        CancellationToken cancellationToken = default)
    {
        if (string.IsNullOrWhiteSpace(osmType))
        {
            throw new ArgumentException("An OSM type (N, W or R) is required.", nameof(osmType));
        }

        var path = "/v1/place/" + Uri.EscapeDataString(osmType.ToUpperInvariant())
            + "/" + osmId.ToString(System.Globalization.CultureInfo.InvariantCulture);
        return Get<ComposedPlaceResponse>(path, cancellationToken);
    }

    /// <summary>
    /// <c>GET /v1/regions</c> — the administrative areas containing a point, most specific first.
    /// </summary>
    /// <param name="lat">Latitude.</param>
    /// <param name="lon">Longitude.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The regions.</returns>
    public Task<ComposedRegionsResponse> GetRegionsAsync(
        double lat,
        double lon,
        CancellationToken cancellationToken = default)
    {
        var query = new GeorsQuery().AddDouble("lat", lat).AddDouble("lon", lon);
        return Get<ComposedRegionsResponse>("/v1/regions" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>GET /v1/search/within</c> — a text or category search restricted to a state or country, with the
    /// paging cursor.
    /// </summary>
    /// <param name="request">The query parameters.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The page of places plus <c>next_cursor</c>.</returns>
    public Task<ComposedSearchWithinResponse> SearchWithinAsync(
        ComposedSearchWithinRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .Add("q", request.Q)
            .Add("category", request.Category)
            .Add("state", request.State)
            .Add("country", request.Country)
            .AddDouble("lat", request.Lat)
            .AddDouble("lon", request.Lon)
            .AddDouble("radius", request.Radius)
            .Add("bbox", request.Bbox?.ToString())
            .AddBool("open_now", request.OpenNow)
            .AddInt("limit", request.Limit)
            .Add("page", request.Page);

        return Get<ComposedSearchWithinResponse>("/v1/search/within" + query.ToQueryString(), cancellationToken);
    }

    /// <summary>
    /// <c>POST /v1/batch</c> — up to 50 requests in one call, with one result per request in the same
    /// order. An individual failure is reported inside its own result, not as an HTTP error.
    /// </summary>
    /// <param name="request">The requests to run.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>One result per request, in request order.</returns>
    public Task<ComposedBatchResponse> BatchAsync(
        ComposedBatchRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        return GeorsHttp.PostJsonAsync<ComposedBatchResponse>(
            _httpClientFactory,
            GeorsServiceCollectionExtensions.ComposedHttpClientName,
            Route("/v1/batch"),
            request,
            cancellationToken);
    }

    /// <summary>
    /// <c>GET /v1/corridor</c> — places along a route, deduplicated by OSM id and sorted by distance to
    /// the polyline.
    /// </summary>
    /// <param name="request">The polyline and filters.</param>
    /// <param name="cancellationToken">Cancels the request.</param>
    /// <returns>The places along the corridor.</returns>
    public Task<ComposedCorridorResponse> CorridorAsync(
        ComposedCorridorRequest request,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);

        var query = new GeorsQuery()
            .Add("polyline", request.Polyline)
            .AddDouble("width", request.Width)
            .Add("category", request.Category)
            .AddBool("open_now", request.OpenNow)
            .AddInt("limit", request.Limit);

        return Get<ComposedCorridorResponse>("/v1/corridor" + query.ToQueryString(), cancellationToken);
    }

    private Task<T> Get<T>(string pathAndQuery, CancellationToken cancellationToken) =>
        GeorsHttp.GetJsonAsync<T>(
            _httpClientFactory,
            GeorsServiceCollectionExtensions.ComposedHttpClientName,
            Route(pathAndQuery),
            cancellationToken);

    private Uri Route(string pathAndQuery) => GeorsUri.Combine(_options.GetComposedBaseUri(), pathAndQuery);
}
