using Geors.Client.Composed;
using Geors.Client.Raw;
using Xunit;

namespace Geors.Client.Tests;

/// <summary>
/// A <c>[Fact]</c> that reports as skipped unless the environment variable it names holds a value, so an
/// opt-in test never claims a pass it did not earn.
/// </summary>
public sealed class LiveFactAttribute : FactAttribute
{
    /// <summary>Creates the attribute.</summary>
    /// <param name="environmentVariable">The variable that must be set for the test to run.</param>
    public LiveFactAttribute(string environmentVariable)
    {
        EnvironmentVariable = environmentVariable;
        if (string.IsNullOrWhiteSpace(Environment.GetEnvironmentVariable(environmentVariable)))
        {
            Skip = $"{environmentVariable} is not set, so the live endpoint is not tested.";
        }
    }

    /// <summary>The environment variable the test needs.</summary>
    public string EnvironmentVariable { get; }
}

/// <summary>
/// Opt-in tests against a live instance: <c>GEORS_BASE_URL</c> for the raw API and
/// <c>GEORS_COMPOSED_BASE_URL</c> for the <c>/v1</c> sidecar. Each is reported as skipped when its
/// variable is unset.
/// </summary>
/// <example>
/// <code>
/// GEORS_BASE_URL=http://10.0.0.242:2322 \
/// GEORS_COMPOSED_BASE_URL=http://10.0.0.242:2323 \
/// dotnet test --filter FullyQualifiedName~IntegrationTests
/// </code>
/// </example>
public sealed class IntegrationTests
{
    [LiveFact("GEORS_BASE_URL")]
    public async Task Live_raw_status_reports_loaded_partitions()
    {
        var raw = RawClient("GEORS_BASE_URL");

        var status = await raw.GetStatusAsync();

        Assert.Equal("ok", status.Status);
        Assert.False(string.IsNullOrWhiteSpace(status.Version));
        Assert.NotEmpty(status.Partitions);
        Assert.All(status.Partitions, p => Assert.True(p.Places is null or > 0));
    }

    [LiveFact("GEORS_BASE_URL")]
    public async Task Live_raw_search_finds_a_place_with_a_geometry()
    {
        var raw = RawClient("GEORS_BASE_URL");

        var response = await raw.SearchAsync(new GeorsSearchRequest { Q = "vancouver", Limit = 3 });

        var feature = Assert.Single(response.Features.Take(1));
        Assert.NotNull(feature.Properties.OsmType);
        Assert.NotNull(feature.Properties.OsmId);
        Assert.NotNull(feature.Properties.CountryCode);
        Assert.NotNull(feature.Geometry);
    }

    [LiveFact("GEORS_BASE_URL")]
    public async Task Live_raw_reverse_answers_a_downtown_point()
    {
        var raw = RawClient("GEORS_BASE_URL");

        var response = await raw.ReverseAsync(new GeorsReverseRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 250,
            Limit = 3,
        });

        foreach (var feature in response.Features)
        {
            Assert.NotNull(feature.Properties.Distance);
        }
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_categories_are_listed()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.GetCategoriesAsync();

        Assert.NotNull(response.Categories);
        Assert.NotEmpty(response.Categories!);
        Assert.All(response.Categories!, c => Assert.False(string.IsNullOrWhiteSpace(c.Term)));
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_nearby_returns_places_with_a_distance()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 1000,
            Limit = 5,
        });

        Assert.NotNull(response.Results);
        foreach (var place in response.Results!)
        {
            Assert.NotNull(place.OsmType);
            Assert.NotNull(place.OsmId);
            Assert.NotNull(place.DistanceM);
        }
    }

    private static GeorsRawClient RawClient(string environmentVariable) =>
        new(
            new SingleHandlerFactory(new HttpClientHandler()),
            new GeorsClientOptions { RawBaseUrl = BaseUrl(environmentVariable) });

    private static GeorsComposedClient ComposedClient(string environmentVariable) =>
        new(
            new SingleHandlerFactory(new HttpClientHandler()),
            new GeorsClientOptions { ComposedBaseUrl = BaseUrl(environmentVariable) });

    private static string BaseUrl(string environmentVariable) =>
        Environment.GetEnvironmentVariable(environmentVariable)!.Trim();
}
