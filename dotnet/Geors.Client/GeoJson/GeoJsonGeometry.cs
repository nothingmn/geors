using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Geors.Client.GeoJson;

/// <summary>
/// A WGS84 position in GeoJSON axis order: longitude first, latitude second.
/// </summary>
/// <param name="Lon">Longitude in <c>[-180, 180]</c>, rounded to 7 decimals by the server (about 1 cm).</param>
/// <param name="Lat">Latitude in <c>[-90, 90]</c>, rounded to 7 decimals by the server.</param>
[JsonConverter(typeof(GeoPositionJsonConverter))]
public readonly record struct GeoPosition(double Lon, double Lat)
{
    /// <summary>Renders the position in the <c>lat,lon</c> order the composed API's polyline parameter uses.</summary>
    /// <returns>A string like <c>49.2827,-123.1207</c>.</returns>
    public string ToLatLonString() =>
        Lat.ToString("R", CultureInfo.InvariantCulture) + "," + Lon.ToString("R", CultureInfo.InvariantCulture);
}

/// <summary>
/// A bounding box in GeoJSON order: <c>[min_lon, min_lat, max_lon, max_lat]</c>. Both the raw API's
/// <c>extent</c> property and its <c>bbox</c> query parameter use this order, which is the reverse of
/// Photon's.
/// </summary>
[JsonConverter(typeof(GeorsBoundingBoxJsonConverter))]
public readonly record struct GeorsBoundingBox(double MinLon, double MinLat, double MaxLon, double MaxLat)
{
    /// <summary>
    /// Renders the box as the raw API's <c>bbox</c> parameter expects it:
    /// <c>min_lon,min_lat,max_lon,max_lat</c>, invariant culture.
    /// </summary>
    public override string ToString() =>
        string.Join(
            ",",
            MinLon.ToString("R", CultureInfo.InvariantCulture),
            MinLat.ToString("R", CultureInfo.InvariantCulture),
            MaxLon.ToString("R", CultureInfo.InvariantCulture),
            MaxLat.ToString("R", CultureInfo.InvariantCulture));

    /// <summary>Parses the <c>min_lon,min_lat,max_lon,max_lat</c> form.</summary>
    /// <param name="value">Four comma-separated numbers.</param>
    /// <returns>The parsed box.</returns>
    /// <exception cref="FormatException">The text does not hold exactly four numbers.</exception>
    public static GeorsBoundingBox Parse(string value)
    {
        ArgumentNullException.ThrowIfNull(value);
        var parts = value.Split(',');
        if (parts.Length != 4)
        {
            throw new FormatException($"A bounding box is four numbers, got {parts.Length}: '{value}'.");
        }

        var numbers = new double[4];
        for (var i = 0; i < 4; i++)
        {
            if (!double.TryParse(parts[i].Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out numbers[i]))
            {
                throw new FormatException($"'{parts[i]}' is not a number in '{value}'.");
            }
        }

        return new GeorsBoundingBox(numbers[0], numbers[1], numbers[2], numbers[3]);
    }
}

/// <summary>
/// A GeoJSON geometry as the raw API returns it. <see cref="Coordinates"/> keeps the wire form exactly;
/// the typed members are filled only for the matching <see cref="Type"/>.
/// </summary>
[JsonConverter(typeof(GeoJsonGeometryJsonConverter))]
public sealed class GeoJsonGeometry
{
    /// <summary>
    /// <c>Point</c>, <c>LineString</c>, <c>MultiLineString</c>, <c>Polygon</c> or <c>MultiPolygon</c>.
    /// Line strings and polygons only appear with <c>geometry=full</c>.
    /// </summary>
    [JsonPropertyName("type")]
    public string Type { get; set; } = string.Empty;

    /// <summary>The raw <c>coordinates</c> member, unparsed. Undefined when the server sent none.</summary>
    [JsonIgnore]
    public JsonElement Coordinates { get; set; }

    /// <summary>The position, when <see cref="Type"/> is <c>Point</c>.</summary>
    [JsonIgnore]
    public GeoPosition? Point { get; set; }

    /// <summary>The positions of a single line, when <see cref="Type"/> is <c>LineString</c>.</summary>
    [JsonIgnore]
    public IReadOnlyList<GeoPosition>? LineString { get; set; }

    /// <summary>One entry per part, when <see cref="Type"/> is <c>MultiLineString</c>.</summary>
    [JsonIgnore]
    public IReadOnlyList<IReadOnlyList<GeoPosition>>? MultiLineString { get; set; }

    /// <summary>
    /// Ring by ring when <see cref="Type"/> is <c>Polygon</c>: the first ring is the outline, any further
    /// ring is a hole.
    /// </summary>
    [JsonIgnore]
    public IReadOnlyList<IReadOnlyList<GeoPosition>>? Polygon { get; set; }

    /// <summary>One entry per polygon part, each ring by ring, when <see cref="Type"/> is <c>MultiPolygon</c>.</summary>
    [JsonIgnore]
    public IReadOnlyList<IReadOnlyList<IReadOnlyList<GeoPosition>>>? MultiPolygon { get; set; }
}

/// <summary>Reads and writes the <c>[lon, lat]</c> pair form.</summary>
public sealed class GeoPositionJsonConverter : JsonConverter<GeoPosition>
{
    /// <inheritdoc />
    public override GeoPosition Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
    {
        if (reader.TokenType == JsonTokenType.Null)
        {
            return default;
        }

        var pair = ReadNumbers(ref reader, 2);
        return new GeoPosition(pair[0], pair[1]);
    }

    /// <inheritdoc />
    public override void Write(Utf8JsonWriter writer, GeoPosition value, JsonSerializerOptions options)
    {
        writer.WriteStartArray();
        writer.WriteNumberValue(value.Lon);
        writer.WriteNumberValue(value.Lat);
        writer.WriteEndArray();
    }

    /// <summary>Reads an array of numbers from the reader, asserting its length.</summary>
    internal static double[] ReadNumbers(ref Utf8JsonReader reader, int expectedLength)
    {
        using var document = JsonDocument.ParseValue(ref reader);
        return ReadNumbers(document.RootElement, expectedLength);
    }

    /// <summary>Reads an array of numbers, asserting its length.</summary>
    internal static double[] ReadNumbers(JsonElement element, int expectedLength)
    {
        if (element.ValueKind != JsonValueKind.Array || element.GetArrayLength() != expectedLength)
        {
            var actual = element.ValueKind == JsonValueKind.Array ? element.GetArrayLength() : 0;
            throw new JsonException(
                $"Expected an array of {expectedLength} numbers, got {element.ValueKind} with {actual} entries.");
        }

        var numbers = new double[expectedLength];
        var index = 0;
        foreach (var item in element.EnumerateArray())
        {
            numbers[index++] = item.GetDouble();
        }

        return numbers;
    }
}

/// <summary>Reads and writes the <c>[min_lon, min_lat, max_lon, max_lat]</c> form.</summary>
public sealed class GeorsBoundingBoxJsonConverter : JsonConverter<GeorsBoundingBox>
{
    /// <inheritdoc />
    public override GeorsBoundingBox Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
    {
        if (reader.TokenType == JsonTokenType.Null)
        {
            return default;
        }

        var box = GeoPositionJsonConverter.ReadNumbers(ref reader, 4);
        return new GeorsBoundingBox(box[0], box[1], box[2], box[3]);
    }

    /// <inheritdoc />
    public override void Write(Utf8JsonWriter writer, GeorsBoundingBox value, JsonSerializerOptions options)
    {
        writer.WriteStartArray();
        writer.WriteNumberValue(value.MinLon);
        writer.WriteNumberValue(value.MinLat);
        writer.WriteNumberValue(value.MaxLon);
        writer.WriteNumberValue(value.MaxLat);
        writer.WriteEndArray();
    }
}

/// <summary>
/// Reads a GeoJSON geometry, filling the typed member that matches its <c>type</c>. A type this library
/// does not model is kept in <see cref="GeoJsonGeometry.Coordinates"/> untouched rather than failing the
/// whole response.
/// </summary>
public sealed class GeoJsonGeometryJsonConverter : JsonConverter<GeoJsonGeometry>
{
    /// <inheritdoc />
    public override GeoJsonGeometry? Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
    {
        if (reader.TokenType == JsonTokenType.Null)
        {
            return null;
        }

        using var document = JsonDocument.ParseValue(ref reader);
        var root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object)
        {
            throw new JsonException($"A GeoJSON geometry is an object, got {root.ValueKind}.");
        }

        var geometry = new GeoJsonGeometry
        {
            Type = root.TryGetProperty("type", out var type) && type.ValueKind == JsonValueKind.String
                ? type.GetString() ?? string.Empty
                : string.Empty,
        };

        if (!root.TryGetProperty("coordinates", out var coordinates))
        {
            return geometry;
        }

        geometry.Coordinates = coordinates.Clone();
        switch (geometry.Type)
        {
            case "Point":
                var point = GeoPositionJsonConverter.ReadNumbers(coordinates, 2);
                geometry.Point = new GeoPosition(point[0], point[1]);
                break;
            case "LineString":
                geometry.LineString = ReadPositions(coordinates);
                break;
            case "MultiLineString":
                geometry.MultiLineString = ReadRings(coordinates);
                break;
            case "Polygon":
                geometry.Polygon = ReadRings(coordinates);
                break;
            case "MultiPolygon":
                geometry.MultiPolygon = ReadPolygons(coordinates);
                break;
        }

        return geometry;
    }

    /// <inheritdoc />
    public override void Write(Utf8JsonWriter writer, GeoJsonGeometry value, JsonSerializerOptions options)
    {
        writer.WriteStartObject();
        writer.WriteString("type", value.Type);
        if (value.Coordinates.ValueKind != JsonValueKind.Undefined)
        {
            writer.WritePropertyName("coordinates");
            value.Coordinates.WriteTo(writer);
        }

        writer.WriteEndObject();
    }

    private static IReadOnlyList<GeoPosition> ReadPositions(JsonElement element)
    {
        RequireArray(element);
        var positions = new List<GeoPosition>(element.GetArrayLength());
        foreach (var item in element.EnumerateArray())
        {
            var pair = GeoPositionJsonConverter.ReadNumbers(item, 2);
            positions.Add(new GeoPosition(pair[0], pair[1]));
        }

        return positions;
    }

    private static IReadOnlyList<IReadOnlyList<GeoPosition>> ReadRings(JsonElement element)
    {
        RequireArray(element);
        var rings = new List<IReadOnlyList<GeoPosition>>(element.GetArrayLength());
        foreach (var item in element.EnumerateArray())
        {
            rings.Add(ReadPositions(item));
        }

        return rings;
    }

    private static IReadOnlyList<IReadOnlyList<IReadOnlyList<GeoPosition>>> ReadPolygons(JsonElement element)
    {
        RequireArray(element);
        var polygons = new List<IReadOnlyList<IReadOnlyList<GeoPosition>>>(element.GetArrayLength());
        foreach (var item in element.EnumerateArray())
        {
            polygons.Add(ReadRings(item));
        }

        return polygons;
    }

    private static void RequireArray(JsonElement element)
    {
        if (element.ValueKind != JsonValueKind.Array)
        {
            throw new JsonException($"Expected an array of coordinates, got {element.ValueKind}.");
        }
    }
}
