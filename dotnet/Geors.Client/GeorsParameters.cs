namespace Geors.Client;

/// <summary>
/// The nine place layers, in the server's enum order. The order is what makes an area "more specific"
/// than another: a <c>locality</c> is more specific than a <c>city</c>, a <c>city</c> than a
/// <c>country</c>.
/// </summary>
public enum GeorsLayer
{
    /// <summary>An address point (housenumber).</summary>
    House,

    /// <summary>A named thing that is not an address.</summary>
    Poi,

    /// <summary>A named highway, with line geometry.</summary>
    Street,

    /// <summary>A named place that is not an administrative area.</summary>
    Locality,

    /// <summary>A sub-city administrative area.</summary>
    District,

    /// <summary>A city or municipality.</summary>
    City,

    /// <summary>A county or regional district.</summary>
    County,

    /// <summary>A state or province.</summary>
    State,

    /// <summary>A country.</summary>
    Country,
}

/// <summary>How much geometry the raw routes return.</summary>
public enum GeorsGeometryMode
{
    /// <summary>Only the place centre as a Point (the server default).</summary>
    Point,

    /// <summary>The stored line or polygon, plus a <c>center</c> property.</summary>
    Full,
}

/// <summary>What <c>/v1/nearest</c> is looking for: a brand, a category term, or either.</summary>
public enum GeorsNearestKind
{
    /// <summary>Either a brand or a category (the server default).</summary>
    Any,

    /// <summary>Treat <c>of</c> as a brand or chain name.</summary>
    Brand,

    /// <summary>Treat <c>of</c> as a category term, or as a raw <c>osm_key:value</c> filter.</summary>
    Category,
}

/// <summary>Wire names for the enums, and parsing back from the layer names the API returns.</summary>
public static class GeorsParameters
{
    /// <summary>The layer name the API uses in <c>layers</c> and returns in <c>type</c>.</summary>
    /// <param name="layer">The layer.</param>
    /// <returns><c>house</c>, <c>poi</c>, <c>street</c>, <c>locality</c>, <c>district</c>, <c>city</c>, <c>county</c>, <c>state</c> or <c>country</c>.</returns>
    public static string ToParameter(this GeorsLayer layer) => layer switch
    {
        GeorsLayer.House => "house",
        GeorsLayer.Poi => "poi",
        GeorsLayer.Street => "street",
        GeorsLayer.Locality => "locality",
        GeorsLayer.District => "district",
        GeorsLayer.City => "city",
        GeorsLayer.County => "county",
        GeorsLayer.State => "state",
        GeorsLayer.Country => "country",
        _ => throw new ArgumentOutOfRangeException(nameof(layer), layer, "Unknown layer."),
    };

    /// <summary>Parses a layer name, including the aliases the server accepts as input.</summary>
    /// <param name="value">A layer name such as <c>poi</c>, or an alias such as <c>venue</c>.</param>
    /// <param name="layer">The parsed layer.</param>
    /// <returns>True when the name or alias is known.</returns>
    public static bool TryParseLayer(string? value, out GeorsLayer layer)
    {
        switch (value)
        {
            case "house":
            case "housenumber":
            case "address":
                layer = GeorsLayer.House;
                return true;
            case "poi":
            case "other":
            case "venue":
                layer = GeorsLayer.Poi;
                return true;
            case "street":
                layer = GeorsLayer.Street;
                return true;
            case "locality":
                layer = GeorsLayer.Locality;
                return true;
            case "district":
                layer = GeorsLayer.District;
                return true;
            case "city":
                layer = GeorsLayer.City;
                return true;
            case "county":
                layer = GeorsLayer.County;
                return true;
            case "state":
                layer = GeorsLayer.State;
                return true;
            case "country":
                layer = GeorsLayer.Country;
                return true;
            default:
                layer = default;
                return false;
        }
    }

    /// <summary>The <c>geometry</c> parameter value.</summary>
    /// <param name="mode">The geometry mode.</param>
    /// <returns><c>point</c> or <c>full</c>.</returns>
    public static string ToParameter(this GeorsGeometryMode mode) => mode switch
    {
        GeorsGeometryMode.Point => "point",
        GeorsGeometryMode.Full => "full",
        _ => throw new ArgumentOutOfRangeException(nameof(mode), mode, "Unknown geometry mode."),
    };

    /// <summary>The <c>kind</c> parameter value of <c>/v1/nearest</c>.</summary>
    /// <param name="kind">The kind.</param>
    /// <returns><c>any</c>, <c>brand</c> or <c>category</c>.</returns>
    public static string ToParameter(this GeorsNearestKind kind) => kind switch
    {
        GeorsNearestKind.Any => "any",
        GeorsNearestKind.Brand => "brand",
        GeorsNearestKind.Category => "category",
        _ => throw new ArgumentOutOfRangeException(nameof(kind), kind, "Unknown kind."),
    };
}
