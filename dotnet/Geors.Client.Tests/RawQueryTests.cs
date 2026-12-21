using Geors.Client.GeoJson;
using Geors.Client.Raw;

namespace Geors.Client.Tests;

/// <summary>
/// What each raw route puts on the wire: parameter names, order, list encoding and the fact that
/// nothing the caller left unset is sent. Assertions read the parsed query, so they check the request
/// the server will receive rather than a string this library produced.
/// </summary>
public sealed class RawQueryTests
{
    private const string Empty = "{\"type\":\"FeatureCollection\",\"features\":[]}";

    [Fact]
    public async Task Search_serialises_every_documented_parameter_in_order()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.SearchAsync(new GeorsSearchRequest
        {
            Q = "coffee",
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 500,
            Bbox = new GeorsBoundingBox(-123.13, 49.28, -123.11, 49.29),
            Country = new[] { "ca", "us" },
            Layers = new[] { GeorsLayer.Poi, GeorsLayer.Street },
            OsmTag = new[] { "amenity:cafe", "!amenity:parking" },
            Limit = 20,
            Lang = "en",
            Autocomplete = false,
            Geometry = GeorsGeometryMode.Full,
        });

        Assert.Equal("/search", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[]
            {
                "q", "lat", "lon", "radius", "bbox", "country", "layers",
                "osm_tag", "osm_tag", "limit", "lang", "autocomplete", "geometry",
            },
            Query.Names(client.LastUri));

        var q = client.LastQuery;
        Assert.Equal("coffee", q[0].Value);
        Assert.Equal("49.2827", q[1].Value);
        Assert.Equal("-123.1207", q[2].Value);
        Assert.Equal("500", q[3].Value);
        Assert.Equal("-123.13,49.28,-123.11,49.29", q[4].Value);
        Assert.Equal("ca,us", q[5].Value);
        Assert.Equal("poi,street", q[6].Value);
        Assert.Equal("amenity:cafe", q[7].Value);
        Assert.Equal("!amenity:parking", q[8].Value);
        Assert.Equal("20", q[9].Value);
        Assert.Equal("en", q[10].Value);
        Assert.Equal("false", q[11].Value);
        Assert.Equal("full", q[12].Value);
    }

    [Fact]
    public async Task Search_sends_nothing_it_was_not_given()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.SearchAsync(new GeorsSearchRequest { Limit = 3 });

        Assert.Equal("/search", client.LastUri.AbsolutePath);
        Assert.Equal("?limit=3", client.LastQueryString);
    }

    [Fact]
    public async Task Search_repeats_osm_tag_and_keeps_a_comma_value_whole()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.SearchAsync(new GeorsSearchRequest
        {
            OsmTag = new[] { "amenity:cafe", "shop:bakery,shop:butcher", "!amenity:parking" },
        });

        Assert.Equal(
            new[] { "amenity:cafe", "shop:bakery,shop:butcher", "!amenity:parking" },
            Query.Values(client.LastUri, "osm_tag"));
    }

    [Fact]
    public async Task Search_encodes_query_text_so_it_arrives_unchanged()
    {
        var client = TestClient.WithBody(Empty);
        const string text = "café & bakery #1 / Main St, 100%";

        await client.Raw.SearchAsync(new GeorsSearchRequest { Q = text });

        Assert.DoesNotContain(" ", client.LastQueryString);
        Assert.DoesNotContain("&q", client.LastQueryString);
        Assert.Equal(new[] { "q" }, Query.Names(client.LastUri));
        Assert.Equal(text, Query.Value(client.LastUri, "q"));
    }

    [Fact]
    public async Task Search_omits_a_whitespace_free_blank_value_only_when_empty()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.SearchAsync(new GeorsSearchRequest { Q = " ", Country = new[] { "" } });

        // "" is skipped; " " is the caller's query and is passed through, because the server decides
        // that whitespace-only text counts as absent.
        Assert.Equal(new[] { "q" }, Query.Names(client.LastUri));
        Assert.Equal(" ", Query.Value(client.LastUri, "q"));
    }

    [Fact]
    public async Task Search_compat_uses_the_api_alias_path()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.SearchCompatAsync(new GeorsSearchRequest { Q = "vancouver" });

        Assert.Equal("/api", client.LastUri.AbsolutePath);
        Assert.Equal("vancouver", Query.Value(client.LastUri, "q"));
    }

    [Fact]
    public async Task Reverse_serialises_point_radius_limit_layers_and_tag()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.ReverseAsync(new GeorsReverseRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 150,
            Limit = 3,
            Layers = new[] { GeorsLayer.House, GeorsLayer.Street },
            OsmTag = new[] { "addr:housenumber" },
            Geometry = GeorsGeometryMode.Full,
        });

        Assert.Equal("/reverse", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[] { "lat", "lon", "radius", "limit", "layers", "osm_tag", "geometry" },
            Query.Names(client.LastUri));
        Assert.Equal("house,street", Query.Value(client.LastUri, "layers"));
        Assert.Equal("150", Query.Value(client.LastUri, "radius"));
    }

    [Fact]
    public async Task Nearest_serialises_limit_radius_and_tags()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.NearestAsync(new GeorsNearestRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Limit = 3,
            Radius = 500,
            Layers = new[] { GeorsLayer.Poi },
            OsmTag = new[] { "amenity:cafe" },
            Lang = "fr",
        });

        Assert.Equal("/nearest", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[] { "lat", "lon", "limit", "radius", "layers", "osm_tag", "lang" },
            Query.Names(client.LastUri));
        Assert.Equal("amenity:cafe", Query.Value(client.LastUri, "osm_tag"));
        Assert.Equal("fr", Query.Value(client.LastUri, "lang"));
    }

    [Fact]
    public async Task Lookup_sends_ids_comma_separated()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.LookupAsync(new GeorsLookupRequest
        {
            OsmIds = new[] { "N42971434", "W118665511", "P1" },
            Country = new[] { "ca" },
        });

        Assert.Equal("/lookup", client.LastUri.AbsolutePath);
        Assert.Equal("N42971434,W118665511,P1", Query.Value(client.LastUri, "osm_ids"));
        Assert.Equal("ca", Query.Value(client.LastUri, "country"));
    }

    [Fact]
    public async Task Contains_sends_its_area_layers_and_geometry()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.ContainsAsync(new GeorsContainsRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Layers = new[] { GeorsLayer.City, GeorsLayer.County, GeorsLayer.State, GeorsLayer.Country },
            Geometry = GeorsGeometryMode.Full,
        });

        Assert.Equal("/contains", client.LastUri.AbsolutePath);
        Assert.Equal(
            new[] { "lat", "lon", "layers", "geometry" },
            Query.Names(client.LastUri));
        Assert.Equal("city,county,state,country", Query.Value(client.LastUri, "layers"));
    }

    [Fact]
    public async Task Status_and_metrics_are_parameterless_gets()
    {
        var client = TestClient.WithResponder((request, _) =>
            Task.FromResult(request.RequestUri!.AbsolutePath == "/metrics"
                ? Responses.Text("geors_partitions 2\n")
                : Responses.Json(Fixtures.Load("status.json"))));

        await client.Raw.GetStatusAsync();
        await client.Raw.GetMetricsAsync();

        Assert.Equal("/status", client.Handler.Requests[0].Uri.AbsolutePath);
        Assert.Equal(string.Empty, client.Handler.Requests[0].Uri.Query);
        Assert.Equal("/metrics", client.Handler.Requests[1].Uri.AbsolutePath);
        Assert.Equal(string.Empty, client.Handler.Requests[1].Uri.Query);
        Assert.Equal(HttpMethod.Get, client.Handler.Requests[1].Method);
    }

    [Fact]
    public async Task Bounding_box_uses_geo_json_order_and_invariant_numbers()
    {
        var client = TestClient.WithBody(Empty);

        await client.Raw.SearchAsync(new GeorsSearchRequest
        {
            Bbox = new GeorsBoundingBox(-141.0027, 41.6751, -52.6194, 83.1139),
        });

        Assert.Equal("-141.0027,41.6751,-52.6194,83.1139", Query.Value(client.LastUri, "bbox"));
        Assert.Equal(
            new GeorsBoundingBox(-141.0027, 41.6751, -52.6194, 83.1139),
            GeorsBoundingBox.Parse("-141.0027,41.6751,-52.6194,83.1139"));
    }
}
