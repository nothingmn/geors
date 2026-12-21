namespace Geors.Client;

/// <summary>
/// Addresses the <see cref="GeorsRawClient"/> and <see cref="GeorsComposedClient"/> talk to.
/// </summary>
/// <remarks>
/// The defaults are the deployment this library was written against: the geors engine on port 2322 and
/// the composed <c>/v1</c> sidecar on port 2323, both on 10.0.0.242, plain HTTP, no authentication.
/// </remarks>
public sealed class GeorsClientOptions
{
    /// <summary>Default address of the raw geors API.</summary>
    public const string DefaultRawBaseUrl = "http://10.0.0.242:2322";

    /// <summary>Default address of the composed <c>/v1</c> sidecar.</summary>
    public const string DefaultComposedBaseUrl = "http://10.0.0.242:2323";

    /// <summary>
    /// Base URL of the raw geors API. Absolute http or https URL; a trailing path prefix is kept.
    /// </summary>
    public string RawBaseUrl { get; set; } = DefaultRawBaseUrl;

    /// <summary>
    /// Base URL of the composed <c>/v1</c> API. Absolute http or https URL; a trailing path prefix is kept.
    /// </summary>
    public string ComposedBaseUrl { get; set; } = DefaultComposedBaseUrl;

    /// <summary>
    /// Per-request timeout applied to both named HTTP clients. Default 30 seconds, chosen to survive a
    /// cold <c>/contains</c> (the server builds a per-country polygon index on first use) and a typo
    /// search (p99 about 1.3 s upstream).
    /// </summary>
    /// <remarks>
    /// This deadline covers the whole exchange, the response body included: the client links it into the
    /// body read rather than relying on <see cref="HttpClient.Timeout"/>, which stops at the response
    /// headers because requests are sent with <see cref="HttpCompletionOption.ResponseHeadersRead"/>. A
    /// server that sends headers and then stalls mid-body therefore fails after this timeout, as a
    /// <see cref="TaskCanceledException"/> wrapped around a <see cref="TimeoutException"/>. A caller's own
    /// <see cref="CancellationToken"/> still cancels independently, and is reported as a plain
    /// cancellation.
    /// </remarks>
    public TimeSpan Timeout { get; set; } = TimeSpan.FromSeconds(30);

    /// <summary>The raw base URL as a validated absolute <see cref="Uri"/>.</summary>
    /// <exception cref="ArgumentException">The configured value is not an absolute http/https URL.</exception>
    public Uri GetRawBaseUri() => GeorsUri.Normalize(RawBaseUrl, nameof(RawBaseUrl));

    /// <summary>The composed base URL as a validated absolute <see cref="Uri"/>.</summary>
    /// <exception cref="ArgumentException">The configured value is not an absolute http/https URL.</exception>
    public Uri GetComposedBaseUri() => GeorsUri.Normalize(ComposedBaseUrl, nameof(ComposedBaseUrl));
}
