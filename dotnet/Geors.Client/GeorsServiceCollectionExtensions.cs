using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.DependencyInjection.Extensions;
using Microsoft.Extensions.Options;

namespace Geors.Client;

/// <summary>Registration of the geors clients with a dependency-injection container.</summary>
public static class GeorsServiceCollectionExtensions
{
    /// <summary>Name of the <see cref="HttpClient"/> used for the raw geors API.</summary>
    public const string RawHttpClientName = "geors-raw";

    /// <summary>Name of the <see cref="HttpClient"/> used for the composed <c>/v1</c> API.</summary>
    public const string ComposedHttpClientName = "geors-composed";

    /// <summary>
    /// Registers <see cref="GeorsRawClient"/> and <see cref="GeorsComposedClient"/> as singletons over two
    /// named <see cref="HttpClient"/>s, so connection handlers are pooled and rotated by the factory.
    /// </summary>
    /// <param name="services">The service collection.</param>
    /// <param name="configure">Sets the base URLs and timeout; the defaults are the 10.0.0.242 deployment.</param>
    /// <returns>The same collection, for chaining.</returns>
    /// <example>
    /// <code>
    /// services.AddGeorsClient(o =>
    /// {
    ///     o.RawBaseUrl = "http://10.0.0.242:2322";
    ///     o.ComposedBaseUrl = "http://10.0.0.242:2323";
    /// });
    /// </code>
    /// </example>
    public static IServiceCollection AddGeorsClient(
        this IServiceCollection services,
        Action<GeorsClientOptions>? configure = null)
    {
        ArgumentNullException.ThrowIfNull(services);

        var optionsBuilder = services.AddOptions<GeorsClientOptions>();
        if (configure is not null)
        {
            optionsBuilder.Configure(configure);
        }

        optionsBuilder.Validate(
            o => IsAbsoluteHttpUrl(o.RawBaseUrl),
            $"RawBaseUrl must be an absolute http or https URL (default {GeorsClientOptions.DefaultRawBaseUrl}).");
        optionsBuilder.Validate(
            o => IsAbsoluteHttpUrl(o.ComposedBaseUrl),
            $"ComposedBaseUrl must be an absolute http or https URL (default {GeorsClientOptions.DefaultComposedBaseUrl}).");

        services
            .AddHttpClient(RawHttpClientName)
            .ConfigureHttpClient((provider, client) =>
            {
                var options = provider.GetRequiredService<IOptions<GeorsClientOptions>>().Value;
                client.Timeout = options.Timeout;
            });

        services
            .AddHttpClient(ComposedHttpClientName)
            .ConfigureHttpClient((provider, client) =>
            {
                var options = provider.GetRequiredService<IOptions<GeorsClientOptions>>().Value;
                client.Timeout = options.Timeout;
            });

        services.TryAddSingleton<GeorsRawClient>();
        services.TryAddSingleton<GeorsComposedClient>();
        return services;
    }

    private static bool IsAbsoluteHttpUrl(string? value) =>
        Uri.TryCreate(value, UriKind.Absolute, out var uri)
        && (uri.Scheme == Uri.UriSchemeHttp || uri.Scheme == Uri.UriSchemeHttps);
}
