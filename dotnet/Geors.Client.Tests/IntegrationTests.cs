using System.Net;
using System.Text.Json;
using System.Text.Json.Nodes;
using Geors.Client.Composed;
using Geors.Client.GeoJson;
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

        var status = await raw.StatusAsync();

        Assert.Equal("ok", status.Status);
        Assert.False(string.IsNullOrWhiteSpace(status.Version));
        Assert.False(string.IsNullOrWhiteSpace(status.Generation));
        Assert.NotEmpty(status.Partitions);
        Assert.All(status.Partitions, p => Assert.True(p.Places is null or > 0));

        // A local source's version carries the file's Unix mtime as a number. Reading it as text is the
        // mistake that made this test the first thing to fail against real data.
        foreach (var source in status.Sources ?? new List<GeorsSourceStatus>())
        {
            Assert.True(source.State?.Version?.Mtime is null or > 0, $"source '{source.Name}' mtime");
        }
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

        var response = await composed.CategoriesAsync();

        Assert.NotNull(response.Categories);
        Assert.NotEmpty(response.Categories!);
        Assert.Equal(response.Categories!.Count, response.Count);
        Assert.All(response.Categories!, c => Assert.False(string.IsNullOrWhiteSpace(c.Term)));

        // Every term expands to at least one osm_key:value filter, and every term carries an alias list
        // (possibly empty). Asserting only on `term` is what let a wrong member name pass unnoticed.
        Assert.All(response.Categories!, c => Assert.NotEmpty(c.Tags!));
        Assert.All(response.Categories!, c => Assert.NotNull(c.Aliases));
        Assert.All(response.Categories!, c => Assert.All(c.Tags!, t => Assert.Contains(':', t)));

        var coffee = Assert.Single(response.Categories!, c => c.Term == "coffee");
        Assert.Equal(new[] { "amenity:cafe" }, coffee.Tags);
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
        Assert.Equal(response.Results!.Count, response.TotalReturned);
        foreach (var place in response.Results!)
        {
            Assert.NotNull(place.OsmType);
            Assert.NotNull(place.OsmId);
            Assert.NotNull(place.DistanceM);
            Assert.False(string.IsNullOrWhiteSpace(place.Category));
            Assert.Contains(':', place.Category!);
        }

        // Sorted by distance ascending, which is the route's promise.
        Assert.Equal(
            response.Results!.Select(p => p.DistanceM!.Value).OrderBy(d => d),
            response.Results!.Select(p => p.DistanceM!.Value));
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_category_terms_narrow_to_the_named_osm_filter()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 500,
            Category = "drug store",
            Limit = 10,
        });

        Assert.NotEmpty(response.Results!);
        Assert.All(
            response.Results!,
            p => Assert.Contains(p.Category, new[] { "amenity:pharmacy", "healthcare:pharmacy" }));
        Assert.All(response.Results!, p => Assert.InRange(p.DistanceM!.Value, 0, 500));
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_nearby_cursor_advances_to_a_different_page()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var first = await composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 500,
            Category = "coffee",
            Limit = 5,
        });

        Assert.Equal(5, first.Results!.Count);
        Assert.False(string.IsNullOrWhiteSpace(first.NextCursor));

        var second = await composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Category = "coffee",
            Limit = 5,
            Page = first.NextCursor,
        });

        Assert.NotEmpty(second.Results!);
        var firstIds = first.Results!.Select(p => (p.OsmType, p.OsmId)).ToHashSet();
        Assert.All(second.Results!, p => Assert.DoesNotContain((p.OsmType, p.OsmId), firstIds));

        // The page boundary is a distance, so everything on page two is at least as far as page one's end.
        Assert.True(
            second.Results![0].DistanceM >= first.Results![^1].DistanceM,
            "page two starts nearer than page one ended");
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_place_detail_round_trips_a_nearby_id()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var nearby = await composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 500,
            Limit = 1,
        });
        var found = Assert.Single(nearby.Results!);

        var detail = await composed.PlaceAsync(found.OsmType!, found.OsmId!.Value);

        Assert.NotNull(detail.Place);
        Assert.Equal(found.OsmId, detail.Place!.OsmId);
        Assert.Equal(found.Name, detail.Place.Name);
        Assert.Equal(found.Category, detail.Place.Category);
        Assert.Null(detail.Place.DistanceM);
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_unknown_category_is_a_bad_request()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var error = await Assert.ThrowsAsync<GeorsApiException>(() => composed.NearbyAsync(
            new ComposedNearbyRequest
            {
                Lat = 49.2827,
                Lon = -123.1207,
                Category = "zzznotaterm",
            }));

        Assert.Equal(HttpStatusCode.BadRequest, error.StatusCode);
        Assert.Equal("bad_request", error.ErrorCode);
        Assert.True(error.IsRequestError);
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_unknown_place_is_a_not_found()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var error = await Assert.ThrowsAsync<GeorsApiException>(() => composed.PlaceAsync("N", 1));

        Assert.Equal(HttpStatusCode.NotFound, error.StatusCode);
        Assert.Equal("not_found", error.ErrorCode);
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_reverse_answers_an_address_and_places()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.ReverseAddressAsync(new ComposedReverseRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
        });

        Assert.NotNull(response.Address);
        Assert.Equal("ca", response.Address!.CountryCode);
        Assert.Equal("Vancouver", response.Address.City);
        Assert.NotEmpty(response.Places!);
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_search_within_applies_the_state_filter()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.SearchWithinAsync(new ComposedSearchWithinRequest
        {
            Category = "drug store",
            State = "British Columbia",
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 2000,
            Limit = 5,
        });

        Assert.NotEmpty(response.Results!);
        Assert.All(response.Results!, p => Assert.Equal("British Columbia", p.Address!.State));
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_batch_answers_each_item_in_order()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.BatchAsync(new ComposedBatchRequest
        {
            Requests =
            {
                new ComposedBatchRequestItem("geocode", new JsonObject
                {
                    ["q"] = "720 Granville St Vancouver",
                    ["limit"] = 1,
                }),
                new ComposedBatchRequestItem("reverse", new JsonObject
                {
                    ["lat"] = 49.2827,
                    ["lon"] = -123.1207,
                }),
                new ComposedBatchRequestItem("zzz_not_an_op"),
            },
        });

        Assert.Equal(3, response.Results!.Count);

        Assert.True(response.Results![0].Ok);
        Assert.Equal(JsonValueKind.Object, response.Results[0].Result!.Value.ValueKind);
        Assert.True(response.Results[0].Result!.Value.TryGetProperty("results", out _));

        Assert.True(response.Results![1].Ok);
        Assert.True(response.Results[1].Result!.Value.TryGetProperty("address", out _));
        Assert.True(response.Results[1].Result!.Value.TryGetProperty("places", out _));

        Assert.False(response.Results![2].Ok);
        Assert.Equal("bad_request", response.Results[2].Error!.Code);
        Assert.False(string.IsNullOrWhiteSpace(response.Results[2].Error!.Message));
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_corridor_dedupes_and_orders_by_distance_to_the_line()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.CorridorAsync(new ComposedCorridorRequest
        {
            Polyline = GeorsPolyline.Format(new[]
            {
                new GeoPosition(-123.1207, 49.2827),
                new GeoPosition(-123.1150, 49.2850),
            }),
            Width = 150,
            Category = "coffee",
        });

        Assert.NotEmpty(response.Results!);
        var ids = response.Results!.Select(p => (p.OsmType, p.OsmId)).ToList();
        Assert.Equal(ids.Count, ids.Distinct().Count());
        Assert.Equal(
            response.Results!.Select(p => p.DistanceM!.Value).OrderBy(d => d),
            response.Results!.Select(p => p.DistanceM!.Value));
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_nearest_reports_the_radius_it_settled_on()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.NearestAsync(new ComposedNearestRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Of = "starbucks",
            Count = 3,
        });

        Assert.NotEmpty(response.Results!);
        Assert.True(response.Results!.Count <= 3);
        Assert.True(response.RadiusUsedM > 0, "radius_used_m should say what the sidecar used");
        Assert.All(response.Results!, p => Assert.NotNull(p.DistanceM));
        Assert.All(response.Results!, p => Assert.Equal("Starbucks", p.Name));
        Assert.Equal(
            response.Results!.Select(p => p.DistanceM!.Value).OrderBy(d => d),
            response.Results!.Select(p => p.DistanceM!.Value));
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_geocode_answers_flat_address_rows()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.GeocodeAsync(new ComposedGeocodeRequest
        {
            Q = "720 Granville St Vancouver",
            Limit = 2,
        });

        Assert.NotEmpty(response.Results!);
        var first = response.Results![0];
        Assert.Contains("720", first.Housenumber!);
        Assert.False(string.IsNullOrWhiteSpace(first.FormattedAddress));
        Assert.Contains("Granville", first.FormattedAddress!);
        Assert.Equal("ca", first.CountryCode);
        Assert.InRange(first.Lat!.Value, 49.2, 49.3);
        Assert.InRange(first.Lon!.Value, -123.2, -123.0);
        Assert.NotNull(first.OsmType);
        Assert.NotNull(first.OsmId);
    }

    [LiveFact("GEORS_COMPOSED_BASE_URL")]
    public async Task Live_composed_regions_lists_areas_from_district_to_country()
    {
        var composed = ComposedClient("GEORS_COMPOSED_BASE_URL");

        var response = await composed.RegionsAsync(49.2827, -123.1207);

        Assert.NotEmpty(response.Regions!);
        Assert.All(response.Regions!, r => Assert.Equal("ca", r.CountryCode));
        Assert.All(response.Regions!, r => Assert.False(string.IsNullOrWhiteSpace(r.Name)));

        // Most specific first, and the country is the last and least specific of them.
        Assert.Equal("country", response.Regions![^1].Layer);
        Assert.Equal("Canada", response.Regions![^1].Name);
        Assert.Contains(response.Regions!, r => r.Layer == "city" && r.Name == "Vancouver");
        Assert.DoesNotContain(response.Regions!, r => r.Layer == "house");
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
