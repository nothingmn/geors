using System.Text.Json;
using Geors.Client.Composed;
using Geors.Client.GeoJson;
using Geors.Client.Raw;

namespace Geors.Client.Tests;

/// <summary>
/// Reading the raw API's GeoJSON. The fixtures are hand-written from the API reference: the feature
/// collection envelope, the upstream property set, and the fork's 33 place-detail properties both
/// present and absent.
/// </summary>
public sealed class RawDeserializationTests
{
    /// <summary>The 31 single-valued place-detail properties; the other two are the payment/diet maps.</summary>
    private static readonly string[] DetailStringProperties =
    {
        "Phone", "Website", "Email", "OpeningHours", "Brand", "BrandWikidata", "BrandWikipedia",
        "Operator", "Wikidata", "Wikipedia", "Cuisine", "Wheelchair", "Takeaway", "Delivery",
        "DriveThrough", "OutdoorSeating", "InternetAccess", "AirConditioning", "Smoking", "Capacity",
        "Rooms", "Stars", "Image", "WebsiteMenu", "Ref", "CheckDate", "Level", "AddrUnit", "Dogs",
        "Reservation", "Atm",
    };

    [Fact]
    public void Search_response_parses_the_envelope_and_upstream_properties()
    {
        var response = Deserialize(Fixtures.Load("search-address.json"));

        Assert.Equal("FeatureCollection", response.Type);
        Assert.Equal(2, response.Features.Count);

        var house = response.Features[0];
        Assert.Equal("Feature", house.Type);
        Assert.Equal("Point", house.Geometry!.Type);
        Assert.Equal(new GeoPosition(-123.1180421, 49.2827912), house.Geometry.Point);

        var properties = house.Properties;
        Assert.Equal("510 West Georgia Street", properties.Name);
        Assert.Equal("510", properties.Housenumber);
        Assert.Equal("West Georgia Street", properties.Street);
        Assert.Equal("V6B 1Z6", properties.Postcode);
        Assert.Equal("Vancouver", properties.City);
        Assert.Equal("Metro Vancouver Regional District", properties.County);
        Assert.Equal("British Columbia", properties.State);
        Assert.Equal("Canada", properties.Country);
        Assert.Equal("CA", properties.CountryCode);
        Assert.Equal("house", properties.Type);
        Assert.Equal("N", properties.OsmType);
        Assert.Equal(42971434, properties.OsmId);
        Assert.Equal("addr", properties.OsmKey);
        Assert.Equal("housenumber", properties.OsmValue);
        Assert.Equal(0.1, properties.Importance);
        Assert.Equal(41.7328, properties.Score);

        // A search by text alone carries no point, so the server omits distance and district.
        Assert.Null(properties.Distance);
        Assert.Null(properties.District);
        Assert.Null(properties.Center);
    }

    [Fact]
    public void Extent_is_a_geo_json_order_bounding_box_not_the_geometry()
    {
        var properties = Deserialize(Fixtures.Load("search-address.json")).Features[0].Properties;

        Assert.Equal(
            new GeorsBoundingBox(-123.1181042, 49.2827501, -123.1179801, 49.2828324),
            properties.Extent);
    }

    [Fact]
    public void All_33_place_detail_properties_parse_when_present()
    {
        var properties = Deserialize(Fixtures.Load("place-details-full.json")).Features[0].Properties;

        foreach (var name in DetailStringProperties)
        {
            var value = typeof(GeorsPlaceProperties).GetProperty(name)!.GetValue(properties);
            Assert.True(value is string text && text.Length > 0, $"{name} was not populated.");
        }

        Assert.NotNull(properties.Payment);
        Assert.NotNull(properties.Diet);

        // Spot-check each family of detail field against the reference example.
        Assert.Equal("+1 604-801-6663", properties.Phone);
        Assert.Equal("https://caffeartigiano.com/locations/georgia", properties.Website);
        Assert.Equal("georgia@caffeartigiano.com", properties.Email);
        Assert.Equal("Mo-Fr 06:00-19:00; Sa-Su 07:00-18:00", properties.OpeningHours);
        Assert.Equal("Caffè Artigiano", properties.Brand);
        Assert.Equal("Q5017166", properties.BrandWikidata);
        Assert.Equal("en:Caffè Artigiano", properties.BrandWikipedia);
        Assert.Equal("Artigiano Coffee Roasters Ltd", properties.Operator);
        Assert.Equal("coffee_shop;bakery", properties.Cuisine);
        Assert.Equal("wlan", properties.InternetAccess);
        Assert.Equal("leashed", properties.Dogs);
        Assert.Equal("limited", properties.Diet!["gluten_free"]);
        Assert.Equal("yes", properties.Payment!["contactless"]);
    }

    [Fact]
    public void Detail_values_stay_strings_even_when_they_look_numeric_or_boolean()
    {
        var properties = Deserialize(Fixtures.Load("place-details-full.json")).Features[0].Properties;

        // capacity, rooms, stars and level are Option<String> in the model and are emitted with
        // as_deref(), so a numeric OSM tag arrives as text and must not be coerced.
        Assert.Equal("48", properties.Capacity);
        Assert.Equal("0", properties.Rooms);
        Assert.Equal("0", properties.Stars);
        Assert.Equal("0", properties.Level);
        Assert.Equal("yes", properties.Wheelchair);
        Assert.Equal("no", properties.Atm);
        Assert.IsType<string>(properties.Capacity);
    }

    [Fact]
    public void Ref_is_read_from_the_ref_key()
    {
        var properties = Deserialize(Fixtures.Load("place-details-full.json")).Features[0].Properties;

        Assert.Equal("CA-0042", properties.Ref);
    }

    [Fact]
    public void Absent_detail_properties_are_null_not_empty()
    {
        var properties = Deserialize(Fixtures.Load("place-minimal.json")).Features[0].Properties;

        foreach (var name in DetailStringProperties)
        {
            Assert.Null(typeof(GeorsPlaceProperties).GetProperty(name)!.GetValue(properties));
        }

        Assert.Null(properties.Payment);
        Assert.Null(properties.Diet);
        Assert.Null(properties.Name);
        Assert.Equal("CA", properties.CountryCode);
        Assert.Equal("poi", properties.Type);
    }

    [Fact]
    public void Geometry_full_returns_polygon_rings_and_moves_the_centre_to_a_property()
    {
        var features = Deserialize(Fixtures.Load("geometry-full.json")).Features;

        var city = features[0];
        Assert.Equal("Polygon", city.Geometry!.Type);
        Assert.NotNull(city.Geometry.Polygon);
        Assert.Equal(2, city.Geometry.Polygon!.Count);
        Assert.Equal(5, city.Geometry.Polygon[0].Count);
        Assert.Equal(new GeoPosition(-123.12, 49.28), city.Geometry.Polygon[0][0]);
        Assert.Equal(new GeoPosition(-123.118, 49.283), city.Geometry.Polygon[1][0]);
        Assert.Equal(new GeoPosition(-123.113952, 49.2608724), city.Properties.Center);
        Assert.Equal(JsonValueKind.Array, city.Geometry.Coordinates.ValueKind);

        var street = features[1];
        Assert.Equal("MultiLineString", street.Geometry!.Type);
        Assert.Equal(2, street.Geometry.MultiLineString!.Count);
        Assert.Equal(new GeoPosition(-123.15, 49.27), street.Geometry.MultiLineString[1][0]);
        Assert.Null(street.Geometry.Polygon);
    }

    [Fact]
    public void Status_parses_partitions_and_source_state()
    {
        var status = JsonSerializer.Deserialize<GeorsStatusResponse>(Fixtures.Load("status.json"), GeorsJson.Options)!;

        Assert.Equal("ok", status.Status);
        Assert.Equal("0.1.0", status.Version);
        Assert.Equal("1797891247.418332091", status.Generation);
        Assert.Equal(1797891302, status.LoadedUnix);

        var partition = Assert.Single(status.Partitions);
        Assert.Equal("ca", partition.Partition);
        Assert.Equal("ca", partition.CountryCode);
        Assert.Equal("Canada", partition.CountryName);
        Assert.Equal(12874311, partition.Places);
        Assert.Equal(8140223, partition.Layers!["house"]);
        Assert.Equal(new GeorsBoundingBox(-141.0027, 41.6751, -52.6194, 83.1139), partition.Bbox);
        Assert.Equal(1797891180, partition.CreatedUnix);

        var source = Assert.Single(status.Sources!);
        Assert.Equal("canada", source.Name);
        Assert.Equal("pbf", source.Format);
        Assert.True(source.Diffs);
        Assert.Equal(4127, source.State!.Version!.Sequence);
        Assert.Equal("2026-12-12T21:21:05Z", source.State.Version.Timestamp);
        // mtime and size are numbers on the wire: a local source publishes the file's Unix mtime, and
        // reading it as a string threw on the first live /status this client ever saw.
        Assert.Equal(1797870911, source.State.Version.Mtime);
        Assert.Equal(6469525046, source.State.Version.Size);
        Assert.Equal(new[] { "ca" }, source.State.Partitions);
        Assert.Equal(1797876000, source.State.Replication!.Timestamp);
        Assert.Null(source.State.LastError);
    }

    [Fact]
    public async Task A_null_or_null_bearing_array_member_becomes_an_empty_or_filtered_list()
    {
        // QA measured `{"results":null}` landing as a null in a member the contract says is an array, so
        // `.Count` on it threw. An explicit null for the array, and a null where an element belongs, both
        // read as what the contract promises: a list, with no null in it.
        var client = TestClient.WithBody("""
            {"results":null,"next_cursor":null,"total_returned":0}
            """);
        Assert.Empty((await client.Composed.NearbyAsync(new ComposedNearbyRequest { Lat = 1, Lon = 2 })).Results);

        var withHole = TestClient.WithBody("""
            {"results":[null,{"osm_type":"N","osm_id":7,"name":"Kept"},null],"next_cursor":null,"total_returned":3}
            """);
        var place = Assert.Single((await withHole.Composed.NearbyAsync(new ComposedNearbyRequest { Lat = 1, Lon = 2 })).Results);
        Assert.Equal(7, place.OsmId);
        Assert.Equal("Kept", place.Name);
    }

    [Fact]
    public async Task A_null_feature_collection_member_reads_as_no_features()
    {
        var client = TestClient.WithBody("""{"type":"FeatureCollection","features":null}""");

        var response = await client.Raw.SearchAsync(new GeorsSearchRequest { Q = "anything" });

        Assert.NotNull(response.Features);
        Assert.Empty(response.Features);
    }

    [Fact]
    public void A_member_whose_absence_means_something_stays_null()
    {
        // Not every collection should be coerced: /status omits `sources` when there is no registry, and
        // the contract asks a caller to tell "no registry" from "an empty one".
        const string body = """
            {"status":"ok","version":"0.1.0","partitions":null}
            """;

        var status = JsonSerializer.Deserialize<GeorsStatusResponse>(body, GeorsJson.Options)!;

        Assert.Empty(status.Partitions);
        Assert.Null(status.Sources);
    }

    [Fact]
    public void Status_without_generation_or_sources_reports_them_as_absent()
    {
        const string body = """
            {"status":"ok","version":"0.1.0","loaded_unix":1,"partitions":[]}
            """;

        var status = JsonSerializer.Deserialize<GeorsStatusResponse>(body, GeorsJson.Options)!;

        Assert.Null(status.Generation);
        Assert.Null(status.Sources);
        Assert.Empty(status.Partitions);
    }

    [Fact]
    public async Task An_empty_collection_is_a_successful_answer()
    {
        var client = TestClient.WithBody("{\"type\":\"FeatureCollection\",\"features\":[]}");

        var result = await client.Raw.ReverseAsync(new GeorsReverseRequest { Lat = 0, Lon = 0 });

        Assert.NotNull(result);
        Assert.Empty(result.Features);
    }

    [Fact]
    public void Unknown_geometry_types_do_not_fail_the_response()
    {
        const string body = """
            {"type":"FeatureCollection","features":[{"type":"Feature",
             "geometry":{"type":"GeometryCollection","coordinates":[1,2]},
             "properties":{"osm_type":"N","osm_id":1}}]}
            """;

        var response = JsonSerializer.Deserialize<GeoJsonFeatureCollection>(body, GeorsJson.Options)!;

        Assert.Equal("GeometryCollection", response.Features[0].Geometry!.Type);
        Assert.Null(response.Features[0].Geometry!.Point);
        Assert.Equal(2, response.Features[0].Geometry!.Coordinates.GetArrayLength());
    }

    private static GeoJsonFeatureCollection Deserialize(string body) =>
        JsonSerializer.Deserialize<GeoJsonFeatureCollection>(body, GeorsJson.Options)!;
}
