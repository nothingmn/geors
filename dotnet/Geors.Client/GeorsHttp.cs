using System.Net;
using System.Text;
using System.Text.Json;

namespace Geors.Client;

/// <summary>
/// The one place a request is made and a response is read: absolute URI from the configured base, send
/// with the caller's <see cref="CancellationToken"/>, map a non-success status to
/// <see cref="GeorsApiException"/>, deserialise a success body with <see cref="GeorsJson.Options"/>.
/// </summary>
internal static class GeorsHttp
{
    /// <summary>Performs a GET and deserialises the JSON body.</summary>
    public static async Task<T> GetJsonAsync<T>(
        IHttpClientFactory httpClientFactory,
        string httpClientName,
        Uri requestUri,
        CancellationToken cancellationToken)
    {
        var body = await GetStringCoreAsync(httpClientFactory, httpClientName, requestUri, cancellationToken)
            .ConfigureAwait(false);
        return Deserialize<T>(body, requestUri);
    }

    /// <summary>Performs a GET and returns the body unparsed (for <c>/metrics</c>).</summary>
    public static Task<string> GetTextAsync(
        IHttpClientFactory httpClientFactory,
        string httpClientName,
        Uri requestUri,
        CancellationToken cancellationToken) =>
        GetStringCoreAsync(httpClientFactory, httpClientName, requestUri, cancellationToken);

    /// <summary>Performs a POST with a JSON body and deserialises the JSON response.</summary>
    public static async Task<TResponse> PostJsonAsync<TResponse>(
        IHttpClientFactory httpClientFactory,
        string httpClientName,
        Uri requestUri,
        object body,
        CancellationToken cancellationToken)
    {
        var json = JsonSerializer.Serialize(body, GeorsJson.Options);
        using var request = new HttpRequestMessage(HttpMethod.Post, requestUri)
        {
            Content = new StringContent(json, Encoding.UTF8, "application/json"),
        };

        var responseBody = await SendAsync(httpClientFactory, httpClientName, request, cancellationToken)
            .ConfigureAwait(false);
        return Deserialize<TResponse>(responseBody, requestUri);
    }

    private static async Task<string> GetStringCoreAsync(
        IHttpClientFactory httpClientFactory,
        string httpClientName,
        Uri requestUri,
        CancellationToken cancellationToken)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, requestUri);
        return await SendAsync(httpClientFactory, httpClientName, request, cancellationToken)
            .ConfigureAwait(false);
    }

    private static async Task<string> SendAsync(
        IHttpClientFactory httpClientFactory,
        string httpClientName,
        HttpRequestMessage request,
        CancellationToken cancellationToken)
    {
        // Fail on an already-cancelled token here rather than relying on the transport to notice: a
        // custom handler (or a buffered response) can otherwise return a body for a cancelled call.
        cancellationToken.ThrowIfCancellationRequested();

        var client = httpClientFactory.CreateClient(httpClientName);

        // `HttpClient.Timeout` only covers the phase up to the response headers, because the request is
        // sent with `ResponseHeadersRead`. A server that sends headers and then stalls mid-body would
        // therefore hang until the caller's own token fired, and the documented 30-second timeout would
        // never apply. Link the configured timeout into the body read so one deadline covers the whole
        // exchange, and report its expiry as the framework's own timeout failure rather than as a
        // cancellation the caller did not ask for.
        var timeout = client.Timeout;
        using var timeoutSource = timeout == Timeout.InfiniteTimeSpan
            ? null
            : new CancellationTokenSource(timeout);
        using var linked = timeoutSource is null
            ? null
            : CancellationTokenSource.CreateLinkedTokenSource(cancellationToken, timeoutSource.Token);
        var token = linked?.Token ?? cancellationToken;

        try
        {
            using var response = await client
                .SendAsync(request, HttpCompletionOption.ResponseHeadersRead, token)
                .ConfigureAwait(false);

            var body = await response.Content.ReadAsStringAsync(token).ConfigureAwait(false);

            if (!response.IsSuccessStatusCode)
            {
                var (code, message) = GeorsErrorParser.Parse(body);
                throw new GeorsApiException(
                    message ?? $"The API answered {(int)response.StatusCode} {response.ReasonPhrase}.",
                    response.StatusCode,
                    code,
                    request.RequestUri,
                    body);
            }

            return body;
        }
        catch (OperationCanceledException) when (
            timeoutSource is not null
            && timeoutSource.IsCancellationRequested
            && !cancellationToken.IsCancellationRequested)
        {
            throw new TaskCanceledException(
                $"The request to {request.RequestUri} did not complete within "
                + $"{timeout.TotalSeconds:0.###}s, the configured client timeout.",
                new TimeoutException());
        }
    }

    private static T Deserialize<T>(string body, Uri requestUri)
    {
        if (string.IsNullOrWhiteSpace(body))
        {
            throw new GeorsProtocolException(
                $"The API answered 200 with an empty body, expected {typeof(T).Name}.",
                requestUri,
                body);
        }

        try
        {
            var value = JsonSerializer.Deserialize<T>(body, GeorsJson.Options);
            return value ?? throw new GeorsProtocolException(
                $"The API answered 'null', expected {typeof(T).Name}.",
                requestUri,
                body);
        }
        catch (JsonException exception)
        {
            throw new GeorsProtocolException(
                $"The response body is not the {typeof(T).Name} the contract describes: {exception.Message}",
                requestUri,
                body,
                exception);
        }
    }
}

/// <summary>
/// Reads an error body from either API. The raw API sends <c>{"error":"text"}</c>; the composed API
/// sends <c>{"error":{"code":"...","message":"..."}}</c>. Both are handled, and anything unreadable
/// falls back to the HTTP status alone rather than throwing over an error.
/// </summary>
internal static class GeorsErrorParser
{
    /// <summary>Extracts the code (composed only) and message from an error body.</summary>
    public static (string? Code, string? Message) Parse(string? body)
    {
        if (string.IsNullOrWhiteSpace(body))
        {
            return (null, null);
        }

        try
        {
            using var document = JsonDocument.Parse(body);
            if (document.RootElement.ValueKind != JsonValueKind.Object
                || !document.RootElement.TryGetProperty("error", out var error))
            {
                return (null, null);
            }

            return error.ValueKind switch
            {
                // Raw API: {"error":"'limit' must be at most 50"}
                JsonValueKind.String => (null, error.GetString()),
                // Composed API: {"error":{"code":"not_found","message":"..."}}
                JsonValueKind.Object => (
                    error.TryGetProperty("code", out var code) && code.ValueKind == JsonValueKind.String
                        ? code.GetString()
                        : null,
                    error.TryGetProperty("message", out var message) && message.ValueKind == JsonValueKind.String
                        ? message.GetString()
                        : null),
                _ => (null, null),
            };
        }
        catch (JsonException)
        {
            return (null, null);
        }
    }
}
