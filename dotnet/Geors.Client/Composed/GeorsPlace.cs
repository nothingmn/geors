using System.Text.Json.Serialization;

namespace Geors.Client.Composed;

/// <summary>
/// The normalised place every <c>/v1</c> route returns. Unlike the raw GeoJSON properties, absent values
/// arrive as explicit JSON <c>null</c>, so a null here means "the source has no such value".
/// </summary>
/// <remarks>
/// The place-detail members carry the same OSM tag text the raw API returns, unmodified: a
/// boolean-looking tag stays <c>"yes"</c> and a numeric one stays <c>"120"</c>.
/// </remarks>
public sealed class GeorsPlace
{
    /// <summary><c>N</c>, <c>W</c> or <c>R</c>.</summary>
    [JsonPropertyName("osm_type")]
    public string? OsmType { get; set; }

    /// <summary>The object's OSM id. Not unique across <see cref="OsmType"/>: key by the pair.</summary>
    [JsonPropertyName("osm_id")]
    public long? OsmId { get; set; }

    /// <summary>Localised name.</summary>
    [JsonPropertyName("name")]
    public string? Name { get; set; }

    /// <summary>The classifying tag as <c>osm_key:value</c>, e.g. <c>amenity:pharmacy</c>.</summary>
    [JsonPropertyName("category")]
    public string? Category { get; set; }

    /// <summary>The structured address, when the place has one.</summary>
    [JsonPropertyName("address")]
    public GeorsAddress? Address { get; set; }

    /// <summary>Latitude of the place centre.</summary>
    [JsonPropertyName("lat")]
    public double? Lat { get; set; }

    /// <summary>Longitude of the place centre.</summary>
    [JsonPropertyName("lon")]
    public double? Lon { get; set; }

    /// <summary>Metres from the query point, when the route asked a distance-shaped question.</summary>
    [JsonPropertyName("distance_m")]
    public double? DistanceM { get; set; }

    /// <summary>Telephone number as written.</summary>
    [JsonPropertyName("phone")]
    public string? Phone { get; set; }

    /// <summary>Business URL.</summary>
    [JsonPropertyName("website")]
    public string? Website { get; set; }

    /// <summary>Contact email address.</summary>
    [JsonPropertyName("email")]
    public string? Email { get; set; }

    /// <summary>OSM <c>opening_hours</c> syntax, verbatim and not parsed.</summary>
    [JsonPropertyName("opening_hours")]
    public string? OpeningHours { get; set; }

    /// <summary>
    /// Tri-state open evaluation of <see cref="OpeningHours"/> at the place's local time:
    /// <c>true</c> definitely open, <c>false</c> definitely closed, <c>null</c> when the hours are absent
    /// or could not be parsed. A null is never treated as open or closed.
    /// </summary>
    [JsonPropertyName("open_now")]
    public bool? OpenNow { get; set; }

    /// <summary>
    /// The <c>status</c> member shown in the contract's example place object. The contract does not
    /// define its value beyond restating the <see cref="OpenNow"/> tri-state, so it is surfaced verbatim
    /// and should not be relied on; read <see cref="OpenNow"/>.
    /// </summary>
    [JsonPropertyName("status")]
    public string? Status { get; set; }

    /// <summary>Chain or brand name.</summary>
    [JsonPropertyName("brand")]
    public string? Brand { get; set; }

    /// <summary>Brand identity as a Wikidata Q-id.</summary>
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

    /// <summary>Restaurant type; OSM values are <c>;</c>-separated.</summary>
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

    /// <summary>Seats or capacity, as a string.</summary>
    [JsonPropertyName("capacity")]
    public string? Capacity { get; set; }

    /// <summary>Number of rooms, as a string.</summary>
    [JsonPropertyName("rooms")]
    public string? Rooms { get; set; }

    /// <summary>Hotel star rating, as a string.</summary>
    [JsonPropertyName("stars")]
    public string? Stars { get; set; }

    /// <summary>URL of a representative image.</summary>
    [JsonPropertyName("image")]
    public string? Image { get; set; }

    /// <summary>Menu URL.</summary>
    [JsonPropertyName("website_menu")]
    public string? WebsiteMenu { get; set; }

    /// <summary>Official reference number.</summary>
    [JsonPropertyName("ref")]
    public string? Ref { get; set; }

    /// <summary>Date the data was last verified, as OSM date text.</summary>
    [JsonPropertyName("check_date")]
    public string? CheckDate { get; set; }

    /// <summary>Floor or level within a building, as a string.</summary>
    [JsonPropertyName("level")]
    public string? Level { get; set; }

    /// <summary>Accepted payment methods, keyed by the <c>payment:*</c> suffix.</summary>
    [JsonPropertyName("payment")]
    public Dictionary<string, string>? Payment { get; set; }

    /// <summary>Dietary options, keyed by the <c>diet:*</c> suffix.</summary>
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

/// <summary>
/// The structured address carried by a composed place and returned as the best answer of
/// <c>/v1/reverse</c>.
/// </summary>
public sealed class GeorsAddress
{
    /// <summary>House number as text.</summary>
    [JsonPropertyName("housenumber")]
    public string? Housenumber { get; set; }

    /// <summary>Street name.</summary>
    [JsonPropertyName("street")]
    public string? Street { get; set; }

    /// <summary>Unit or suite within the building.</summary>
    [JsonPropertyName("unit")]
    public string? Unit { get; set; }

    /// <summary>City or municipality.</summary>
    [JsonPropertyName("city")]
    public string? City { get; set; }

    /// <summary>County or regional district.</summary>
    [JsonPropertyName("county")]
    public string? County { get; set; }

    /// <summary>State or province.</summary>
    [JsonPropertyName("state")]
    public string? State { get; set; }

    /// <summary>Postal code as text.</summary>
    [JsonPropertyName("postcode")]
    public string? Postcode { get; set; }

    /// <summary>Country name.</summary>
    [JsonPropertyName("country")]
    public string? Country { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country code, lowercase in the composed API's examples.</summary>
    [JsonPropertyName("country_code")]
    public string? CountryCode { get; set; }
}
