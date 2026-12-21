using System.Globalization;

namespace Geors.Client;

/// <summary>Base-URL normalisation and path combination.</summary>
internal static class GeorsUri
{
    /// <summary>
    /// Validates an absolute http/https base URL and returns it with a trailing slash so relative
    /// paths resolve against it without dropping the last segment.
    /// </summary>
    public static Uri Normalize(string? value, string parameterName)
    {
        if (string.IsNullOrWhiteSpace(value))
        {
            throw new ArgumentException("A base URL is required.", parameterName);
        }

        if (!Uri.TryCreate(value.Trim(), UriKind.Absolute, out var uri)
            || (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps))
        {
            throw new ArgumentException(
                $"'{parameterName}' must be an absolute http or https URL, got '{value}'.",
                parameterName);
        }

        var text = uri.AbsoluteUri;
        return text.EndsWith('/') ? uri : new Uri(text + "/", UriKind.Absolute);
    }

    /// <summary>Resolves a route path (with or without a leading slash) against a normalised base URL.</summary>
    public static Uri Combine(Uri baseUri, string pathAndQuery) =>
        new(baseUri, pathAndQuery.TrimStart('/'));
}

/// <summary>
/// Builds an <c>application/x-www-form-urlencoded</c> query string. Only values the caller set are
/// emitted, in the order they were added; nothing is validated here, because the server does that and
/// reports a 400 with the reason.
/// </summary>
internal sealed class GeorsQuery
{
    private readonly List<string> _parts = new(8);

    /// <summary>Adds a single value, skipped when null or empty.</summary>
    public GeorsQuery Add(string name, string? value)
    {
        if (!string.IsNullOrEmpty(value))
        {
            _parts.Add(name + "=" + Uri.EscapeDataString(value));
        }

        return this;
    }

    /// <summary>Adds <c>true</c>/<c>false</c>, skipped when null.</summary>
    public GeorsQuery AddBool(string name, bool? value) =>
        value is null ? this : Add(name, value.Value ? "true" : "false");

    /// <summary>Adds a number in invariant culture, skipped when null.</summary>
    public GeorsQuery AddInt(string name, int? value) =>
        value is null ? this : Add(name, value.Value.ToString(CultureInfo.InvariantCulture));

    /// <summary>Adds a number in invariant round-trip form, skipped when null.</summary>
    public GeorsQuery AddDouble(string name, double? value) =>
        value is null ? this : Add(name, value.Value.ToString("R", CultureInfo.InvariantCulture));

    /// <summary>Adds a comma-separated list, skipped when null or when every entry is blank.</summary>
    public GeorsQuery AddCsv(string name, IEnumerable<string>? values)
    {
        if (values is null)
        {
            return this;
        }

        var kept = values.Where(v => !string.IsNullOrWhiteSpace(v)).ToList();
        return kept.Count == 0 ? this : Add(name, string.Join(",", kept));
    }

    /// <summary>
    /// Adds one parameter per value (<c>name=a&amp;name=b</c>), which is how <c>osm_tag</c> is repeated.
    /// </summary>
    public GeorsQuery AddRepeated(string name, IEnumerable<string>? values)
    {
        if (values is null)
        {
            return this;
        }

        foreach (var value in values)
        {
            if (!string.IsNullOrWhiteSpace(value))
            {
                _parts.Add(name + "=" + Uri.EscapeDataString(value));
            }
        }

        return this;
    }

    /// <summary>The query string including its leading <c>?</c>, or an empty string.</summary>
    public string ToQueryString() => _parts.Count == 0 ? string.Empty : "?" + string.Join("&", _parts);
}
