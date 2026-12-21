using Geors.Client.Composed;

namespace Geors.Client.Tests;

/// <summary>
/// Reading the composed <c>/v1</c> responses: the common place object, the tri-state <c>open_now</c>,
/// the paging cursor, and one test per documented response shape.
/// </summary>
public sealed class ComposedDeserializationTests
{
    [Fact]
    public async Task Nearby_parses_places_cursor_and_count()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-nearby.json"));

        var response = await client.Composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 500,
        });

        Assert.Equal(2, response.Results!.Count);
        Assert.Equal(2, response.TotalReturned);
        Assert.Equal("eyJvIjoyMH0=", response.NextCursor);

        var pharmacy = response.Results[0];
        Assert.Equal("N", pharmacy.OsmType);
        Assert.Equal(123456, pharmacy.OsmId);
        Assert.Equal("Example Pharmacy", pharmacy.Name);
        Assert.Equal("amenity:pharmacy", pharmacy.Category);
        Assert.Equal(49.2827, pharmacy.Lat);
        Assert.Equal(-123.1207, pharmacy.Lon);
        Assert.Equal(213.4, pharmacy.DistanceM);
        Assert.Equal("+1 604 555 0100", pharmacy.Phone);
        Assert.Equal("Mo-Fr 09:00-18:00", pharmacy.OpeningHours);
        Assert.True(pharmacy.OpenNow);
        Assert.Equal("ExampleChain", pharmacy.Brand);
        Assert.Equal("yes", pharmacy.Payment!["cash"]);
        Assert.Null(pharmacy.Diet);

        var address = pharmacy.Address!;
        Assert.Equal("12", address.Housenumber);
        Assert.Equal("Main St", address.Street);
        Assert.Equal("Burnaby", address.City);
        Assert.Equal("Greater Vancouver", address.County);
        Assert.Equal("British Columbia", address.State);
        Assert.Equal("V5H", address.Postcode);
        Assert.Equal("Canada", address.Country);
        Assert.Equal("ca", address.CountryCode);
        Assert.Null(address.Unit);
    }

    [Fact]
    public async Task Nearby_keeps_a_null_address_and_a_null_open_now_as_null()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-nearby.json"));

        var response = await client.Composed.NearbyAsync(new ComposedNearbyRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Radius = 500,
        });

        var chemist = response.Results![1];
        Assert.Null(chemist.Address);
        Assert.Null(chemist.OpenNow);
        Assert.Null(chemist.OpeningHours);
        Assert.Equal("hello@otherchemist.example", chemist.Email);
        Assert.Equal(402.9, chemist.DistanceM);
    }

    [Theory]
    [InlineData("\"open_now\": true", true)]
    [InlineData("\"open_now\": false", false)]
    [InlineData("\"open_now\": null", null)]
    [InlineData("", null)]
    public async Task Open_now_is_tri_state(string member, bool? expected)
    {
        var json = member.Length == 0
            ? "{\"place\":{\"osm_type\":\"N\",\"osm_id\":1,\"opening_hours\":\"Mo-Fr 09:00-18:00\"}}"
            : "{\"place\":{\"osm_type\":\"N\",\"osm_id\":1," + member + "}}";
        var client = TestClient.WithBody(json);

        var response = await client.Composed.PlaceAsync("N", 1);

        Assert.Equal(expected, response.Place!.OpenNow);
    }

    [Fact]
    public async Task Place_parses_the_full_common_place_object()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-place.json"));

        var response = await client.Composed.PlaceAsync("N", 1877362233);
        var place = response.Place!;

        Assert.Equal("Caffè Artigiano", place.Name);
        Assert.Equal("amenity:cafe", place.Category);
        Assert.Equal(49.2828402, place.Lat);
        Assert.Equal(-123.1209111, place.Lon);
        Assert.Null(place.DistanceM);
        Assert.Equal("+1 604-801-6663", place.Phone);
        Assert.Equal("https://caffeartigiano.com/locations/georgia", place.Website);
        Assert.Equal("georgia@caffeartigiano.com", place.Email);
        Assert.Equal("Mo-Fr 06:00-19:00; Sa-Su 07:00-18:00", place.OpeningHours);
        Assert.True(place.OpenNow);
        Assert.Equal("Caffè Artigiano", place.Brand);
        Assert.Equal("Q5017166", place.BrandWikidata);
        Assert.Equal("en:Caffè Artigiano", place.BrandWikipedia);
        Assert.Equal("Artigiano Coffee Roasters Ltd", place.Operator);
        Assert.Equal("Q5017166", place.Wikidata);
        Assert.Equal("en:Caffè Artigiano", place.Wikipedia);
        Assert.Equal("coffee_shop;bakery", place.Cuisine);
        Assert.Equal("yes", place.Wheelchair);
        Assert.Equal("yes", place.Takeaway);
        Assert.Equal("yes", place.Delivery);
        Assert.Equal("no", place.DriveThrough);
        Assert.Equal("yes", place.OutdoorSeating);
        Assert.Equal("wlan", place.InternetAccess);
        Assert.Equal("yes", place.AirConditioning);
        Assert.Equal("no", place.Smoking);
        Assert.Equal("48", place.Capacity);
        Assert.Equal("0", place.Rooms);
        Assert.Equal("0", place.Stars);
        Assert.NotNull(place.Image);
        Assert.Equal("https://caffeartigiano.com/menu", place.WebsiteMenu);
        Assert.Equal("CA-0042", place.Ref);
        Assert.Equal("2026-03-14", place.CheckDate);
        Assert.Equal("0", place.Level);
        Assert.Equal("leashed", place.Dogs);
        Assert.Equal("no", place.Reservation);
        Assert.Equal("no", place.Atm);
        Assert.Equal("yes", place.Payment!["contactless"]);
        Assert.Equal("limited", place.Diet!["gluten_free"]);
    }

    [Fact]
    public async Task A_place_carries_open_now_as_its_only_tri_state_and_ignores_an_unexpected_member()
    {
        // The contract's example place object showed a "status" string restating open_now; no /v1 route
        // actually sends it (checked against the live sidecar on 2026-12-21), so it is not modelled. An
        // unexpected member must not break deserialisation of a place that has one.
        const string json = """
            {"place":{"osm_type":"N","osm_id":3744771325,"name":"Shoppers Drug Mart","open_now":true,
             "opening_hours":"Mo-Su 08:00-22:00","distance_m":135.1,
             "status":"open_now is true|false|null (null = hours absent or unparseable)"}}
            """;
        var client = TestClient.WithBody(json);

        var place = (await client.Composed.PlaceAsync("N", 3744771325)).Place!;

        Assert.True(place.OpenNow);
        Assert.Equal("Mo-Su 08:00-22:00", place.OpeningHours);
        Assert.Equal(135.1, place.DistanceM);
        Assert.Null(typeof(GeorsPlace).GetProperty("Status"));
    }

    [Fact]
    public async Task Nearest_parses_radius_used_and_a_closed_place()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-nearest.json"));

        var response = await client.Composed.NearestAsync(new ComposedNearestRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
            Of = "Caffè Artigiano",
        });

        Assert.Equal(4200, response.RadiusUsedM);
        var cafe = Assert.Single(response.Results!);
        Assert.False(cafe.OpenNow);
        Assert.Equal(18.7, cafe.DistanceM);
        Assert.Equal("763", cafe.Address!.Housenumber);
        Assert.Equal("210", cafe.Address.Unit);
    }

    [Fact]
    public async Task Geocode_parses_formatted_rows()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-geocode.json"));

        var response = await client.Composed.GeocodeAsync(new ComposedGeocodeRequest { Q = "510 West Georgia" });

        Assert.Equal(2, response.Results!.Count);
        var house = response.Results[0];
        Assert.Equal("510 West Georgia Street, Vancouver, BC V6B 1Z6, Canada", house.FormattedAddress);
        Assert.Equal("510", house.Housenumber);
        Assert.Equal("West Georgia Street", house.Street);
        Assert.Equal("Vancouver", house.City);
        Assert.Equal("Metro Vancouver Regional District", house.County);
        Assert.Equal("British Columbia", house.State);
        Assert.Equal("V6B 1Z6", house.Postcode);
        Assert.Equal("Canada", house.Country);
        Assert.Equal("ca", house.CountryCode);
        Assert.Equal(49.2827912, house.Lat);
        Assert.Equal(-123.1180421, house.Lon);
        Assert.Equal("house", house.Type);
        Assert.Equal(0.1, house.Importance);
        Assert.Equal(41.7328, house.Score);
        Assert.Equal("N", house.OsmType);
        Assert.Equal(42971434, house.OsmId);

        Assert.Null(response.Results[1].Housenumber);
        Assert.Equal("street", response.Results[1].Type);
    }

    [Fact]
    public async Task Reverse_parses_the_address_and_the_nearby_places()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-reverse.json"));

        var response = await client.Composed.ReverseAddressAsync(new ComposedReverseRequest
        {
            Lat = 49.2827,
            Lon = -123.1207,
        });

        var address = response.Address!;
        Assert.Equal("700", address.Housenumber);
        Assert.Equal("West Georgia Street", address.Street);
        Assert.Null(address.Unit);
        Assert.Equal("Vancouver", address.City);
        Assert.Equal("V7Y 1A1", address.Postcode);
        Assert.Equal("ca", address.CountryCode);

        var cafe = Assert.Single(response.Places!);
        Assert.Equal("Caffè Artigiano", cafe.Name);
        Assert.Null(cafe.OpenNow);
    }

    [Fact]
    public async Task Regions_are_listed_most_specific_first()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-regions.json"));

        var response = await client.Composed.RegionsAsync(49.2827, -123.1207);

        Assert.Equal(4, response.Regions!.Count);
        Assert.Equal(new[] { "city", "county", "state", "country" }, response.Regions.Select(r => r.Layer));
        Assert.Equal("Vancouver", response.Regions[0].Name);
        Assert.Equal("ca", response.Regions[0].CountryCode);
    }

    [Fact]
    public async Task Categories_parse_the_count_terms_and_their_tags()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-categories.json"));

        var response = await client.Composed.CategoriesAsync();

        // The fixture is the sidecar's whole catalogue, captured from the live service: the count it
        // reports is the length of the list, which is the invariant worth pinning.
        Assert.Equal(response.Categories!.Count, response.Count);
        Assert.Equal(114, response.Count);

        var coffee = Assert.Single(response.Categories, c => c.Term == "coffee");
        Assert.Equal(new[] { "amenity:cafe" }, coffee.Tags);
        Assert.Contains("espresso", coffee.Aliases!);

        // "drug store" is an alias of "pharmacy" rather than a term of its own, and a term can expand to
        // more than one filter.
        var pharmacy = Assert.Single(response.Categories, c => c.Term == "pharmacy");
        Assert.Equal(new[] { "amenity:pharmacy", "healthcare:pharmacy" }, pharmacy.Tags);
        Assert.Contains("drug store", pharmacy.Aliases!);
        Assert.DoesNotContain(response.Categories, c => c.Term == "drug store");
    }

    [Fact]
    public async Task Categories_carry_an_empty_alias_list_rather_than_a_null_one()
    {
        const string json = """
            {"count":1,"categories":[{"term":"atm","tags":["amenity:atm"],"aliases":[]}]}
            """;
        var client = TestClient.WithBody(json);

        var response = await client.Composed.CategoriesAsync();

        var entry = Assert.Single(response.Categories!);
        Assert.Empty(entry.Aliases!);
        Assert.Equal(1, response.Count);
    }

    [Fact]
    public async Task Search_within_parses_a_last_page()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-search-within.json"));

        var response = await client.Composed.SearchWithinAsync(new ComposedSearchWithinRequest
        {
            Category = "drug store",
            State = "British Columbia",
        });

        Assert.Null(response.NextCursor);
        Assert.Single(response.Results!);
        Assert.Equal("Example Pharmacy", response.Results![0].Name);
    }

    [Fact]
    public async Task Corridor_parses_its_places()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-corridor.json"));

        var response = await client.Composed.CorridorAsync(new ComposedCorridorRequest
        {
            Polyline = "49.2827,-123.1207;49.29,-123.11",
        });

        var place = Assert.Single(response.Results!);
        Assert.Equal("Route Coffee", place.Name);
        Assert.Equal("24/7", place.OpeningHours);
        Assert.True(place.OpenNow);
        Assert.Equal(42.0, place.DistanceM);
    }

    [Fact]
    public async Task Batch_returns_one_result_per_request_in_request_order()
    {
        var client = TestClient.WithBody(Fixtures.Load("v1-batch.json"));

        var response = await client.Composed.BatchAsync(new ComposedBatchRequest
        {
            Requests =
            {
                new ComposedBatchRequestItem("geocode"),
                new ComposedBatchRequestItem("detail"),
                new ComposedBatchRequestItem("detail"),
            },
        });

        Assert.Equal(3, response.Results!.Count);
        Assert.All(response.Results, r => Assert.True(r.Ok || r.Error is not null));

        Assert.True(response.Results[0].Ok);
        Assert.Equal(
            "510 West Georgia Street, Vancouver, BC V6B 1Z6, Canada",
            response.Results[0].Result!.Value
                .GetProperty("results")[0]
                .GetProperty("formatted_address")
                .GetString());

        Assert.True(response.Results[1].Ok);
        Assert.Equal(
            "Caffè Artigiano",
            response.Results[1].Result!.Value.GetProperty("place").GetProperty("name").GetString());

        Assert.False(response.Results[2].Ok);
        Assert.Null(response.Results[2].Result);
        Assert.Equal("not_found", response.Results[2].Error!.Code);
        Assert.Equal("detail: unknown place N1", response.Results[2].Error!.Message);
    }
}
