using System.Text.Json;
using System.Text.Json.Nodes;
using Geors.Client.Composed;
using Geors.Client.GeoJson;

namespace Geors.Client.Tests;

/// <summary>
/// What each composed route puts on the wire. The paths, parameter names and value forms are taken from
/// the wrapper contract: <c>/v1/nearby</c>, <c>/v1/nearest</c>, <c>/v1/geocode</c>, <c>/v1/reverse</c>,
/// <c>/v1/place/{type}/{id}</c>, <c>/v1/regions</c>, <c>/v1/search/within</c>, <c>/v1/batch</c> and
/// <c>/v1/corridor</c>.
/// </summary>
public sealed class ComposedQueryTests
{
    private const string EmptyNearby = "{\"results\":[],\"next_cursor\":null,\"total_returned\":0}";

    [Fact]
    public async Task Nearby_serialises_its_parameters_in_order()
    {
        var client = TestClient.WithBody(EmptyNearby);

        await client.Composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 500,
            Category = "drug store",
            OpenNow = true,
            Limit = 25,
        });

        Assert.Equal("/v1/nearby", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[] { "lat", "lon", "radius", "category", "open_now", "limit" },
            Query.Names(client.LastUri));
        Assert.Equal("49.2827", Query.Value(client.LastUri, "lat"));
        Assert.Equal("500", Query.Value(client.LastUri, "radius"));
        Assert.Equal("drug store", Query.Value(client.LastUri, "category"));
        Assert.Equal("true", Query.Value(client.LastUri, "open_now"));
        Assert.Equal("25", Query.Value(client.LastUri, "limit"));
    }

    [Fact]
    public async Task Nearby_passes_the_cursor_back_as_page()
    {
        var client = TestClient.WithBody(EmptyNearby);

        await client.Composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 500,
            Page = "eyJvIjoyMH0=",
        });

        Assert.Equal("eyJvIjoyMH0=", Query.Value(client.LastUri, "page"));
    }

    [Fact]
    public async Task Nearest_serialises_of_kind_count_and_radius()
    {
        var client = TestClient.WithBody("{\"results\":[],\"radius_used_m\":0}");

        await client.Composed.NearestAsync(new ComposedNearestRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Of = "starbucks",
            Kind = GeorsNearestKind.Brand,
            Count = 3,
            MaxRadius = 20000,
            OpenNow = false,
        });

        Assert.Equal("/v1/nearest", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[] { "lat", "lon", "of", "kind", "count", "max_radius", "open_now" },
            Query.Names(client.LastUri));
        Assert.Equal("starbucks", Query.Value(client.LastUri, "of"));
        Assert.Equal("brand", Query.Value(client.LastUri, "kind"));
        Assert.Equal("3", Query.Value(client.LastUri, "count"));
        Assert.Equal("20000", Query.Value(client.LastUri, "max_radius"));
        Assert.Equal("false", Query.Value(client.LastUri, "open_now"));
    }

    [Fact]
    public async Task Geocode_serialises_text_and_the_biasing_point()
    {
        var client = TestClient.WithBody("{\"results\":[]}");

        await client.Composed.GeocodeAsync(new ComposedGeocodeRequest
        {
            Q = "510 West Georgia Street",
            Country = "ca",
            NearLat = 49.2827,
            NearLon = -123.1207,
            Limit = 3,
        });

        Assert.Equal("/v1/geocode", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[] { "q", "country", "near_lat", "near_lon", "limit" },
            Query.Names(client.LastUri));
        Assert.Equal("510 West Georgia Street", Query.Value(client.LastUri, "q"));
        Assert.Equal("49.2827", Query.Value(client.LastUri, "near_lat"));
    }

    [Fact]
    public async Task Reverse_address_serialises_the_point_and_radius()
    {
        var client = TestClient.WithBody("{\"address\":null,\"places\":[]}");

        await client.Composed.ReverseAddressAsync(new ComposedReverseRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 150,
        });

        Assert.Equal("/v1/reverse", client.LastUri.AbsolutePath);
        Assert.Equal(new[] { "lat", "lon", "radius" }, Query.Names(client.LastUri));
    }

    [Fact]
    public async Task Place_builds_the_id_path_and_uppercases_the_type()
    {
        var client = TestClient.WithBody("{\"place\":null}");

        await client.Composed.PlaceAsync("n", 1877362233);

        Assert.Equal("/v1/place/N/1877362233", client.LastUri.AbsolutePath);
        Assert.Equal(string.Empty, client.LastUri.Query);
        Assert.Equal(HttpMethod.Get, client.Handler.Last.Method);
    }

    [Fact]
    public async Task Place_rejects_a_blank_type_before_sending()
    {
        var client = TestClient.WithBody("{\"place\":null}");

        await Assert.ThrowsAsync<ArgumentException>(() => client.Composed.PlaceAsync(" ", 1));
        Assert.Empty(client.Handler.Requests);
    }

    [Fact]
    public async Task Regions_serialises_the_point()
    {
        var client = TestClient.WithBody("{\"regions\":[]}");

        await client.Composed.GetRegionsAsync(49.2827, -123.1207);

        Assert.Equal("/v1/regions", client.LastUri.AbsolutePath);
        Assert.Equal(new[] { "lat", "lon" }, Query.Names(client.LastUri));
        Assert.Equal("-123.1207", Query.Value(client.LastUri, "lon"));
    }

    [Fact]
    public async Task Search_within_carries_the_state_filter_window_and_cursor()
    {
        var client = TestClient.WithBody("{\"results\":[],\"next_cursor\":null}");

        await client.Composed.SearchWithinAsync(new ComposedSearchWithinRequest
        {
            Category = "coffee",
            State = "British Columbia",
            Country = "ca",
            Bbox = new GeorsBoundingBox(-123.13, 49.28, -123.11, 49.29),
            OpenNow = true,
            Limit = 20,
            Page = "cursor-2",
        });

        Assert.Equal("/v1/search/within", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[] { "category", "state", "country", "bbox", "open_now", "limit", "page" },
            Query.Names(client.LastUri));
        Assert.Equal("British Columbia", Query.Value(client.LastUri, "state"));
        Assert.Equal("-123.13,49.28,-123.11,49.29", Query.Value(client.LastUri, "bbox"));
    }

    [Fact]
    public async Task Corridor_sends_the_polyline_latitude_first()
    {
        var client = TestClient.WithBody("{\"results\":[]}");

        await client.Composed.CorridorAsync(new ComposedCorridorRequest
        {
            Polyline = GeorsPolyline.Format(new[]
            {
                new GeoPosition(-123.1207, 49.2827),
                new GeoPosition(-123.1100, 49.2900),
            }),
            Width = 200,
            Category = "coffee",
            OpenNow = true,
            Limit = 50,
        });

        Assert.Equal("/v1/corridor", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[] { "polyline", "width", "category", "open_now", "limit" },
            Query.Names(client.LastUri));

        // The contract's polyline is "lat,lon;lat,lon" — the reverse of GeoJSON order.
        Assert.Equal("49.2827,-123.1207;49.29,-123.11", Query.Value(client.LastUri, "polyline"));
    }

    [Fact]
    public async Task Batch_posts_the_requests_in_order_with_their_parameters()
    {
        var client = TestClient.WithBody("{\"results\":[]}");

        await client.Composed.BatchAsync(new ComposedBatchRequest
        {
            Requests =
            {
                new ComposedBatchRequestItem("geocode", new JsonObject { ["q"] = "510 West Georgia Street", ["limit"] = 1 }),
                new ComposedBatchRequestItem("detail", new JsonObject { ["osm_type"] = "N", ["osm_id"] = 1877362233 }),
                new ComposedBatchRequestItem("reverse", new JsonObject { ["lat"] = 49.2827, ["lon"] = -123.1207 }),
            },
        });

        Assert.Equal(HttpMethod.Post, client.Handler.Last.Method);
        Assert.Equal("/v1/batch", client.LastUri.AbsolutePath);

        using var body = JsonDocument.Parse(client.Handler.Last.Body!);
        var requests = body.RootElement.GetProperty("requests");
        Assert.Equal(3, requests.GetArrayLength());
        Assert.Equal("geocode", requests[0].GetProperty("op").GetString());
        Assert.Equal("510 West Georgia Street", requests[0].GetProperty("params").GetProperty("q").GetString());
        Assert.Equal("detail", requests[1].GetProperty("op").GetString());
        Assert.Equal(1877362233, requests[1].GetProperty("params").GetProperty("osm_id").GetInt64());
        Assert.Equal("reverse", requests[2].GetProperty("op").GetString());
        Assert.Equal(49.2827, requests[2].GetProperty("params").GetProperty("lat").GetDouble(), 4);
    }

    [Fact]
    public async Task Categories_is_a_parameterless_get()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-categories.json"));

        await client.Composed.GetCategoriesAsync();

        Assert.Equal("/v1/categories", client.LastUri.AbsolutePath);
        Assert.Equal(string.Empty, client.LastUri.Query);
    }
}
