using System.Net;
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

        await client.Composed.GetCategoriesAsync();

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
