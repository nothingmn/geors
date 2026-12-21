using System.Text.Json.Serialization;

namespace Geors.Client.GeoJson;

/// <summary>
/// The envelope every place-returning raw route answers with:
/// <c>{"type":"FeatureCollection","features":[...]}</c>. There is no bbox, count or metadata, and a
/// query that matches nothing is a 200 with an empty <see cref="Features"/> list.
/// </summary>
public sealed class GeoJsonFeatureCollection
{
    /// <summary>Always <c>FeatureCollection</c>.</summary>
    [JsonPropertyName("type")]
    public string Type { get; set; } = "FeatureCollection";

    /// <summary>The matching places. Empty when nothing matched; the server has no total count.</summary>
    [JsonPropertyName("features")]
    [JsonConverter(typeof(GeorsListConverter<GeoJsonFeature>))]
    public List<GeoJsonFeature> Features { get; set; } = new();
}

/// <summary>A single place: a geometry plus its <see cref="GeorsPlaceProperties"/>.</summary>
public sealed class GeoJsonFeature
{
    /// <summary>Always <c>Feature</c>.</summary>
    [JsonPropertyName("type")]
    public string Type { get; set; } = "Feature";

    /// <summary>
    /// The place geometry: a Point by default, or the stored line/polygon with <c>geometry=full</c>
    /// (in which case <see cref="GeorsPlaceProperties.Center"/> carries the centre).
    /// </summary>
    [JsonPropertyName("geometry")]
    public GeoJsonGeometry? Geometry { get; set; }

    /// <summary>The place itself. Every key except the few always-present ones may be absent.</summary>
    [JsonPropertyName("properties")]
    public GeorsPlaceProperties Properties { get; set; } = new();
}

/// <summary>
/// The properties bag every raw route returns, identical across <c>/search</c>, <c>/reverse</c>,
/// <c>/nearest</c>, <c>/lookup</c> and <c>/contains</c>.
/// </summary>
/// <remarks>
/// <para>
/// Optional members are omitted by the server when the source has no value — never sent as
/// <c>null</c> or <c>""</c> — so a null here means "absent", not "empty".
/// </para>
/// <para>
/// Every place-detail member below is the OSM tag text as a JSON string, unmodified: a boolean-looking
/// tag stays <c>"yes"</c> and a numeric one stays <c>"120"</c>. The only structured members are
/// <see cref="Payment"/> and <see cref="Diet"/>, whose keys and values are strings.
/// </para>
/// </remarks>
public sealed class GeorsPlaceProperties
{
    /// <summary>The localised name; absent for most houses and for unnamed objects.</summary>
    [JsonPropertyName("name")]
    public string? Name { get; set; }

    /// <summary>House number as text, e.g. <c>12a</c> or <c>12-14</c>.</summary>
    [JsonPropertyName("housenumber")]
    public string? Housenumber { get; set; }

    /// <summary>Street name of the address.</summary>
    [JsonPropertyName("street")]
    public string? Street { get; set; }

    /// <summary>Postal code as text.</summary>
    [JsonPropertyName("postcode")]
    public string? Postcode { get; set; }

    /// <summary>Sub-city unit (district, suburb) from the boundary hierarchy.</summary>
    [JsonPropertyName("district")]
    public string? District { get; set; }

    /// <summary>City or municipality.</summary>
    [JsonPropertyName("city")]
    public string? City { get; set; }

    /// <summary>County or regional district.</summary>
    [JsonPropertyName("county")]
    public string? County { get; set; }

    /// <summary>State or province.</summary>
    [JsonPropertyName("state")]
    public string? State { get; set; }

    /// <summary>Country name, localised with <c>lang</c>.</summary>
    [JsonPropertyName("country")]
    public string? Country { get; set; }

    /// <summary>
    /// Uppercase ISO 3166-1 alpha-2 code, e.g. <c>CA</c>. Always present; falls back to the partition
    /// code when the place has no country of its own.
    /// </summary>
    [JsonPropertyName("countrycode")]
    public string? CountryCode { get; set; }

    /// <summary>
    /// Layer name: <c>house</c>, <c>poi</c>, <c>street</c>, <c>locality</c>, <c>district</c>,
    /// <c>city</c>, <c>county</c>, <c>state</c> or <c>country</c>. Always present. The accepted layer
    /// aliases (<c>housenumber</c>, <c>address</c>, <c>other</c>, <c>venue</c>) are never emitted here.
    /// </summary>
    [JsonPropertyName("type")]
    public string? Type { get; set; }

    /// <summary><c>N</c>, <c>W</c> or <c>R</c>. Always present.</summary>
    [JsonPropertyName("osm_type")]
    public string? OsmType { get; set; }

    /// <summary>
    /// The object's OSM id. Always present, but not unique across <see cref="OsmType"/>: key results by
    /// the pair.
    /// </summary>
    [JsonPropertyName("osm_id")]
    public long? OsmId { get; set; }

    /// <summary>OSM key of the classifying tag, e.g. <c>amenity</c>. Always present.</summary>
    [JsonPropertyName("osm_key")]
    public string? OsmKey { get; set; }

    /// <summary>OSM value of the classifying tag, e.g. <c>cafe</c>. Always present.</summary>
    [JsonPropertyName("osm_value")]
    public string? OsmValue { get; set; }

    /// <summary>
    /// The object's bounding box in GeoJSON order. Not the geometry: a merged street's extent spans the
    /// whole street.
    /// </summary>
    [JsonPropertyName("extent")]
    public GeorsBoundingBox? Extent { get; set; }

    /// <summary>
    /// Metres from the query point, one decimal. Present only when the request carried a location:
    /// never on <c>/lookup</c>, always <c>0.0</c> on <c>/contains</c>.
    /// </summary>
    [JsonPropertyName("distance")]
    public double? Distance { get; set; }

    /// <summary>
    /// Ranking score, 4 decimals. Its meaning differs per route (relevance, proximity factor, importance
    /// or a constant) and it is comparable only within one response.
    /// </summary>
    [JsonPropertyName("score")]
    public double? Score { get; set; }

    /// <summary>Static importance in <c>[0, 1]</c>, 3 decimals. Always present.</summary>
    [JsonPropertyName("importance")]
    public double? Importance { get; set; }

    /// <summary>The place centre as <c>[lon, lat]</c>; present only with <c>geometry=full</c>.</summary>
    [JsonPropertyName("center")]
    public GeoPosition? Center { get; set; }

    /// <summary>Telephone number as written, possibly with country code, spaces and <c>/</c> separators.</summary>
    [JsonPropertyName("phone")]
    public string? Phone { get; set; }

    /// <summary>Business URL, as written; it may lack a scheme.</summary>
    [JsonPropertyName("website")]
    public string? Website { get; set; }

    /// <summary>Contact email address.</summary>
    [JsonPropertyName("email")]
    public string? Email { get; set; }

    /// <summary>
    /// OSM <c>opening_hours</c> syntax, verbatim and not parsed. Use the composed API's <c>open_now</c>
    /// for an interpretation.
    /// </summary>
    [JsonPropertyName("opening_hours")]
    public string? OpeningHours { get; set; }

    /// <summary>Chain or brand name. Also indexed as a name, so it affects search ranking.</summary>
    [JsonPropertyName("brand")]
    public string? Brand { get; set; }

    /// <summary>Brand identity as a Wikidata Q-id, e.g. <c>Q37158</c> — a stable chain key.</summary>
    [JsonPropertyName("brand_wikidata")]
    public string? BrandWikidata { get; set; }

    /// <summary>Brand Wikipedia article in <c>lang:Title</c> form.</summary>
    [JsonPropertyName("brand_wikipedia")]
    public string? BrandWikipedia { get; set; }

    /// <summary>Operating company.</summary>
    [JsonPropertyName("operator")]
    public string? Operator { get; set; }

    /// <summary>The place's own Wikidata Q-id.</summary>
    [JsonPropertyName("wikidata")]
    public string? Wikidata { get; set; }

    /// <summary>The place's own Wikipedia article in <c>lang:Title</c> form.</summary>
    [JsonPropertyName("wikipedia")]
    public string? Wikipedia { get; set; }

    /// <summary>Restaurant type; OSM values are <c>;</c>-separated, e.g. <c>pizza;italian</c>.</summary>
    [JsonPropertyName("cuisine")]
    public string? Cuisine { get; set; }

    /// <summary>Accessibility: <c>yes</c>, <c>no</c>, <c>limited</c> or <c>designated</c>.</summary>
    [JsonPropertyName("wheelchair")]
    public string? Wheelchair { get; set; }

    /// <summary>Takeaway food: <c>yes</c>, <c>no</c> or <c>only</c>.</summary>
    [JsonPropertyName("takeaway")]
    public string? Takeaway { get; set; }

    /// <summary>Delivery offered: <c>yes</c> or <c>no</c>.</summary>
    [JsonPropertyName("delivery")]
    public string? Delivery { get; set; }

    /// <summary>Drive-through window: <c>yes</c> or <c>no</c>.</summary>
    [JsonPropertyName("drive_through")]
    public string? DriveThrough { get; set; }

    /// <summary>Outdoor seating: <c>yes</c>, <c>no</c>, <c>sidewalk</c> or <c>street</c>.</summary>
    [JsonPropertyName("outdoor_seating")]
    public string? OutdoorSeating { get; set; }

    /// <summary>Internet for customers: <c>wlan</c>, <c>no</c>, <c>terminal</c> or <c>yes</c>.</summary>
    [JsonPropertyName("internet_access")]
    public string? InternetAccess { get; set; }

    /// <summary>Air conditioning: <c>yes</c> or <c>no</c>.</summary>
    [JsonPropertyName("air_conditioning")]
    public string? AirConditioning { get; set; }

    /// <summary>Smoking policy: <c>no</c>, <c>outside</c>, <c>yes</c> or <c>isolated</c>.</summary>
    [JsonPropertyName("smoking")]
    public string? Smoking { get; set; }

    /// <summary>Seats or capacity. A string even when the OSM value is numeric, e.g. <c>"120"</c>.</summary>
    [JsonPropertyName("capacity")]
    public string? Capacity { get; set; }

    /// <summary>Number of rooms (hotels), as a string, e.g. <c>"48"</c>.</summary>
    [JsonPropertyName("rooms")]
    public string? Rooms { get; set; }

    /// <summary>Hotel star rating, as a string, e.g. <c>"4"</c>.</summary>
    [JsonPropertyName("stars")]
    public string? Stars { get; set; }

    /// <summary>URL of a representative image; always a third-party host.</summary>
    [JsonPropertyName("image")]
    public string? Image { get; set; }

    /// <summary>Menu URL.</summary>
    [JsonPropertyName("website_menu")]
    public string? WebsiteMenu { get; set; }

    /// <summary>Official reference number.</summary>
    [JsonPropertyName("ref")]
    public string? Ref { get; set; }

    /// <summary>Date the data was last verified: OSM date text, <c>YYYY-MM-DD</c> in practice, not normalised.</summary>
    [JsonPropertyName("check_date")]
    public string? CheckDate { get; set; }

    /// <summary>Floor or level within a building, as a string: <c>0</c>, <c>-1</c>, <c>2;3</c> all arrive as text.</summary>
    [JsonPropertyName("level")]
    public string? Level { get; set; }

    /// <summary>Unit or suite within the building; complements <see cref="Housenumber"/>.</summary>
    [JsonPropertyName("addr_unit")]
    public string? AddrUnit { get; set; }

    /// <summary>
    /// Accepted payment methods, keyed by the <c>payment:*</c> suffix (<c>cash</c>, <c>credit_cards</c>,
    /// <c>contactless</c>, …) with the tag text as the value. Absent when the map is empty.
    /// </summary>
    [JsonPropertyName("payment")]
    public Dictionary<string, string>? Payment { get; set; }

    /// <summary>
    /// Dietary options, keyed by the <c>diet:*</c> suffix (<c>vegan</c>, <c>vegetarian</c>,
    /// <c>gluten_free</c>, …) with the tag text as the value. Absent when the map is empty.
    /// </summary>
    [JsonPropertyName("diet")]
    public Dictionary<string, string>? Diet { get; set; }

    /// <summary>Dogs allowed: <c>yes</c>, <c>no</c>, <c>leashed</c> or <c>outside</c>.</summary>
    [JsonPropertyName("dogs")]
    public string? Dogs { get; set; }

    /// <summary>Reservations: <c>yes</c>, <c>no</c>, <c>required</c> or <c>recommended</c>.</summary>
    [JsonPropertyName("reservation")]
    public string? Reservation { get; set; }

    /// <summary>ATM on the premises: <c>yes</c> or <c>no</c>.</summary>
    [JsonPropertyName("atm")]
    public string? Atm { get; set; }
}
