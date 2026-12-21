using System.Text.Json;
using System.Text.Json.Serialization;
using Geors.Client.GeoJson;

namespace Geors.Client;

/// <summary>The serializer settings this library reads API responses with.</summary>
/// <remarks>
/// Every model names its JSON members explicitly, so the settings carry no naming policy and are safe
/// for a caller to reuse. The converters are also applied by attribute on the types themselves, so a
/// caller who brings their own <see cref="JsonSerializerOptions"/> still gets them.
/// </remarks>
public static class GeorsJson
{
    /// <summary>Shared read/write options.</summary>
    public static JsonSerializerOptions Options { get; } = Create();

    /// <summary>Creates a fresh set of options (a copy, so callers may modify it).</summary>
    /// <returns>New options configured like <see cref="Options"/>.</returns>
    public static JsonSerializerOptions Create()
    {
        var options = new JsonSerializerOptions
        {
            PropertyNameCaseInsensitive = true,
            ReadCommentHandling = JsonCommentHandling.Skip,
            AllowTrailingCommas = true,
            DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        };

        options.Converters.Add(new GeoJsonGeometryJsonConverter());
        options.Converters.Add(new GeoPositionJsonConverter());
        options.Converters.Add(new GeorsBoundingBoxJsonConverter());
        return options;
    }
}
