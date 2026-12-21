using System.Diagnostics;
using System.Net;
using System.Text;
using Geors.Client.Composed;
using Geors.Client.Raw;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Options;

namespace Geors.Client.Tests;

/// <summary>
/// Which base URL each client talks to, that a cancellation reaches the wire, and that the DI
/// registration wires both clients over the configured addresses.
/// </summary>
public sealed class RoutingAndCancellationTests
{
    private const string Empty = "{\"type\":\"FeatureCollection\",\"features\":[]}";

    [Fact]
    public async Task The_raw_client_uses_the_raw_base_url()
    {
        var options = new GeorsClientOptions
        {
            RawBaseUrl = "http://192.0.2.10:2322",
            ComposedBaseUrl = "http://192.0.2.11:2323",
        };
        var client = TestClient.WithBody(Empty, HttpStatusCode.OK, options);

        await client.Raw.SearchAsync(new GeorsSearchRequest { Q = "x" });

        Assert.Equal("http", client.LastUri.Scheme);
        Assert.Equal("192.0.2.10", client.LastUri.Host);
        Assert.Equal(2322, client.LastUri.Port);
        Assert.Equal(GeorsServiceCollectionExtensions.RawHttpClientName, client.Factory.CreatedClientNames[^1]);
    }

    [Fact]
    public async Task The_composed_client_uses_the_composed_base_url()
    {
        var options = new GeorsClientOptions
        {
            RawBaseUrl = "http://192.0.2.10:2322",
            ComposedBaseUrl = "http://192.0.2.11:2323",
        };
        var client = TestClient.WithBody("{\"categories\":[]}", HttpStatusCode.OK, options);

        await client.Composed.CategoriesAsync();

        Assert.Equal("192.0.2.11", client.LastUri.Host);
        Assert.Equal(2323, client.LastUri.Port);
        Assert.Equal("/v1/categories", client.LastUri.AbsolutePath);
        Assert.Equal(GeorsServiceCollectionExtensions.ComposedHttpClientName, client.Factory.CreatedClientNames[^1]);
    }

    [Fact]
    public async Task A_base_url_with_a_path_prefix_is_kept()
    {
        var options = new GeorsClientOptions { RawBaseUrl = "http://192.0.2.10:8000/geors/" };
        var client = TestClient.WithBody(Empty, HttpStatusCode.OK, options);

        await client.Raw.SearchAsync(new GeorsSearchRequest { Q = "x" });

        Assert.Equal("/geors/search", client.LastUri.AbsolutePath);
    }

    [Fact]
    public void The_documented_defaults_are_the_242_deployment()
    {
        var options = new GeorsClientOptions();

        Assert.Equal("http://10.0.0.242:2322", options.RawBaseUrl);
        Assert.Equal("http://10.0.0.242:2323", options.ComposedBaseUrl);
        Assert.Equal("http://10.0.0.242:2322", GeorsClientOptions.DefaultRawBaseUrl);
        Assert.Equal("http://10.0.0.242:2323", GeorsClientOptions.DefaultComposedBaseUrl);
        Assert.Equal(2322, options.GetRawBaseUri().Port);
        Assert.Equal(2323, options.GetComposedBaseUri().Port);
    }

    [Theory]
    [InlineData("")]
    [InlineData("10.0.0.242:2322")]
    [InlineData("ftp://10.0.0.242:2322")]
    [InlineData("not a url")]
    public void A_base_url_that_is_not_absolute_http_is_rejected(string value)
    {
        var options = new GeorsClientOptions { RawBaseUrl = value };

        Assert.Throws<ArgumentException>(() => options.GetRawBaseUri());
    }

    [Fact]
    public async Task An_already_cancelled_token_aborts_before_anything_is_sent()
    {
        var client = TestClient.WithBody(Empty);
        using var cancellation = new CancellationTokenSource();
        await cancellation.CancelAsync();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(
            () => client.Raw.SearchAsync(new GeorsSearchRequest { Q = "x" }, cancellation.Token));
    }

    [Fact]
    public async Task Cancelling_mid_flight_propagates_to_the_caller()
    {
        using var cancellation = new CancellationTokenSource();
        var client = TestClient.WithResponder(async (_, token) =>
        {
            await Task.Delay(TimeSpan.FromSeconds(30), token);
            return Responses.Json(Empty);
        });

        var call = client.Composed.NearbyAsync(
            new ComposedNearbyRequest { Lat = 49.28, Lon = -123.12, Radius = 500 },
            cancellation.Token);

        await Task.Delay(50);
        await cancellation.CancelAsync();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => call);
    }

    [Fact]
    public async Task The_configured_timeout_bounds_a_body_that_stalls_after_the_headers()
    {
        // QA measured the opposite of what the option promises: with Timeout = 1s and a body that
        // stalled 5s after the headers, the call returned normally after 5021 ms, because the request is
        // sent with ResponseHeadersRead and HttpClient.Timeout only covers the header phase. The client
        // now links its timeout into the body read, so one deadline covers the whole exchange.
        var handler = new RecordingHandler((_, _) => Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK)
        {
            Content = new StallingContent(TimeSpan.FromSeconds(5), "{\"status\":\"ok\"}"),
        }));
        var raw = new GeorsRawClient(
            new FixedTimeoutFactory(handler, TimeSpan.FromSeconds(1)),
            new GeorsClientOptions { Timeout = TimeSpan.FromSeconds(1) });

        var stopwatch = Stopwatch.StartNew();
        var exception = await Assert.ThrowsAsync<TaskCanceledException>(() => raw.StatusAsync());
        stopwatch.Stop();

        // Bounded by the timeout, not by the 5-second stall.
        Assert.InRange(stopwatch.ElapsedMilliseconds, 300, 3000);
        Assert.IsType<TimeoutException>(exception.InnerException);
        Assert.Contains("configured client timeout", exception.Message);
    }

    [Fact]
    public async Task A_caller_cancelling_the_body_read_is_still_reported_as_a_cancellation()
    {
        // The timeout's expiry must not be confused with the caller's: a caller who cancels gets the
        // standard cancellation, so existing catch blocks keep working.
        using var cancellation = new CancellationTokenSource();
        var handler = new RecordingHandler((_, _) => Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK)
        {
            Content = new StallingContent(TimeSpan.FromSeconds(30), "{}"),
        }));
        var raw = new GeorsRawClient(
            new FixedTimeoutFactory(handler, TimeSpan.FromSeconds(20)),
            new GeorsClientOptions { Timeout = TimeSpan.FromSeconds(20) });

        var call = raw.StatusAsync(cancellation.Token);
        await Task.Delay(100);
        await cancellation.CancelAsync();

        var exception = await Assert.ThrowsAsync<TaskCanceledException>(() => call);
        Assert.NotEqual("TimeoutException", exception.InnerException?.GetType().Name);
    }

    /// <summary>An HTTP client with a fixed timeout over one handler.</summary>
    private sealed class FixedTimeoutFactory : IHttpClientFactory
    {
        private readonly HttpMessageHandler _handler;
        private readonly TimeSpan _timeout;

        public FixedTimeoutFactory(HttpMessageHandler handler, TimeSpan timeout)
        {
            _handler = handler;
            _timeout = timeout;
        }

        public HttpClient CreateClient(string name) =>
            new(_handler, disposeHandler: false) { Timeout = _timeout };
    }

    /// <summary>A body that yields its headers immediately and its content after a delay.</summary>
    private sealed class StallingContent : HttpContent
    {
        private readonly TimeSpan _delay;
        private readonly string _body;

        public StallingContent(TimeSpan delay, string body)
        {
            _delay = delay;
            _body = body;
        }

        // The three-argument overload, so the token the client passes to the body read reaches the
        // delay: this is what a real network stream does when the socket is aborted.
        protected override async Task SerializeToStreamAsync(
            Stream stream,
            TransportContext? context,
            CancellationToken cancellationToken)
        {
            await Task.Delay(_delay, cancellationToken).ConfigureAwait(false);
            var bytes = Encoding.UTF8.GetBytes(_body);
            await stream.WriteAsync(bytes, cancellationToken).ConfigureAwait(false);
        }

        protected override Task SerializeToStreamAsync(Stream stream, TransportContext? context) =>
            SerializeToStreamAsync(stream, context, CancellationToken.None);

        protected override bool TryComputeLength(out long length)
        {
            length = 0;
            return false;
        }
    }

    [Fact]
    public void AddGeorsClient_registers_both_clients_and_applies_the_timeout()
    {
        var services = new ServiceCollection();
        services.AddLogging();
        services.AddGeorsClient(options =>
        {
            options.RawBaseUrl = "http://10.0.0.242:1234";
            options.ComposedBaseUrl = "http://10.0.0.242:5678";
            options.Timeout = TimeSpan.FromSeconds(7);
        });

        using var provider = services.BuildServiceProvider();

        Assert.NotNull(provider.GetRequiredService<GeorsRawClient>());
        Assert.NotNull(provider.GetRequiredService<GeorsComposedClient>());

        var factory = provider.GetRequiredService<IHttpClientFactory>();
        Assert.Equal(TimeSpan.FromSeconds(7), factory.CreateClient(GeorsServiceCollectionExtensions.RawHttpClientName).Timeout);
        Assert.Equal(TimeSpan.FromSeconds(7), factory.CreateClient(GeorsServiceCollectionExtensions.ComposedHttpClientName).Timeout);

        var options = provider.GetRequiredService<IOptions<GeorsClientOptions>>().Value;
        Assert.Equal("http://10.0.0.242:1234", options.RawBaseUrl);
        Assert.Equal("http://10.0.0.242:5678", options.ComposedBaseUrl);
    }

    [Fact]
    public void AddGeorsClient_rejects_a_base_url_that_is_not_a_url()
    {
        var services = new ServiceCollection();
        services.AddLogging();
        services.AddGeorsClient(options => options.RawBaseUrl = "nonsense");

        using var provider = services.BuildServiceProvider();

        Assert.Throws<OptionsValidationException>(
            () => provider.GetRequiredService<IOptions<GeorsClientOptions>>().Value);
    }
}
