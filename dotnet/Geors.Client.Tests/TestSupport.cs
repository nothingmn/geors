using System.Net;
using System.Text;

namespace Geors.Client.Tests;

/// <summary>One request the fake handler saw.</summary>
internal sealed record RecordedRequest(HttpMethod Method, Uri Uri, string? Body);

/// <summary>Builds canned responses.</summary>
internal static class Responses
{
    public static HttpResponseMessage Json(string body, HttpStatusCode status = HttpStatusCode.OK) =>
        new(status) { Content = new StringContent(body, Encoding.UTF8, "application/json") };

    public static HttpResponseMessage Text(string body) =>
        new(HttpStatusCode.OK) { Content = new StringContent(body, Encoding.UTF8, "text/plain") };
}

/// <summary>A handler that records what it was asked and answers from a delegate.</summary>
internal sealed class RecordingHandler : HttpMessageHandler
{
    private readonly Func<HttpRequestMessage, CancellationToken, Task<HttpResponseMessage>> _respond;

    public RecordingHandler(Func<HttpRequestMessage, CancellationToken, Task<HttpResponseMessage>> respond) =>
        _respond = respond;

    public RecordingHandler(string body, HttpStatusCode status = HttpStatusCode.OK)
        : this((_, _) => Task.FromResult(Responses.Json(body, status)))
    {
    }

    public List<RecordedRequest> Requests { get; } = new();

    public RecordedRequest Last => Requests.Count > 0
        ? Requests[^1]
        : throw new InvalidOperationException("No request reached the handler.");

    protected override async Task<HttpResponseMessage> SendAsync(
        HttpRequestMessage request,
        CancellationToken cancellationToken)
    {
        var body = request.Content is null
            ? null
            : await request.Content.ReadAsStringAsync(CancellationToken.None);
        Requests.Add(new RecordedRequest(request.Method, request.RequestUri!, body));
        return await _respond(request, cancellationToken);
    }
}

/// <summary>An <see cref="IHttpClientFactory"/> handing out clients over one handler.</summary>
internal sealed class SingleHandlerFactory : IHttpClientFactory
{
    private readonly HttpMessageHandler _handler;

    public SingleHandlerFactory(HttpMessageHandler handler) => _handler = handler;

    public List<string> CreatedClientNames { get; } = new();

    public HttpClient CreateClient(string name)
    {
        CreatedClientNames.Add(name);
        return new HttpClient(_handler, disposeHandler: false);
    }
}

/// <summary>Fixture files copied beside the test assembly.</summary>
internal static class Fixtures
{
    public static string Load(string fileName) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", fileName));
}

/// <summary>Reads a request URI's query string the way the server would.</summary>
internal static class Query
{
    public static IReadOnlyList<KeyValuePair<string, string>> Parse(Uri uri)
    {
        var query = uri.Query;
        if (query.Length <= 1)
        {
            return Array.Empty<KeyValuePair<string, string>>();
        }

        return query
            .TrimStart('?')
            .Split('&', StringSplitOptions.RemoveEmptyEntries)
            .Select(part =>
            {
                var separator = part.IndexOf('=');
                return separator < 0
                    ? new KeyValuePair<string, string>(Uri.UnescapeDataString(part), string.Empty)
                    : new KeyValuePair<string, string>(
                        Uri.UnescapeDataString(part[..separator]),
                        Uri.UnescapeDataString(part[(separator + 1)..]));
            })
            .ToList();
    }

    public static IReadOnlyList<string> Names(Uri uri) => Parse(uri).Select(p => p.Key).ToList();

    public static string? Value(Uri uri, string name) =>
        Parse(uri).Where(p => p.Key == name).Select(p => p.Value).FirstOrDefault();

    public static IReadOnlyList<string> Values(Uri uri, string name) =>
        Parse(uri).Where(p => p.Key == name).Select(p => p.Value).ToList();
}

/// <summary>Both clients over one recording handler, with the capture the assertions read.</summary>
internal sealed class TestClient
{
    private TestClient(RecordingHandler handler, GeorsClientOptions options)
    {
        Handler = handler;
        Options = options;
        Factory = new SingleHandlerFactory(handler);
        Raw = new GeorsRawClient(Factory, options);
        Composed = new GeorsComposedClient(Factory, options);
    }

    public RecordingHandler Handler { get; }

    public SingleHandlerFactory Factory { get; }

    public GeorsClientOptions Options { get; }

    public GeorsRawClient Raw { get; }

    public GeorsComposedClient Composed { get; }

    public Uri LastUri => Handler.Last.Uri;

    public string LastQueryString => LastUri.Query;

    public IReadOnlyList<KeyValuePair<string, string>> LastQuery => Query.Parse(LastUri);

    public static TestClient WithBody(
        string body,
        HttpStatusCode status = HttpStatusCode.OK,
        GeorsClientOptions? options = null) =>
        new(new RecordingHandler(body, status), options ?? new GeorsClientOptions());

    public static TestClient WithResponder(
        Func<HttpRequestMessage, CancellationToken, Task<HttpResponseMessage>> respond,
        GeorsClientOptions? options = null) =>
        new(new RecordingHandler(respond), options ?? new GeorsClientOptions());
}
