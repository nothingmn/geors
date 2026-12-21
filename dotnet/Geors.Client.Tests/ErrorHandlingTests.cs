using System.Net;
using Geors.Client.Composed;
using Geors.Client.Raw;

namespace Geors.Client.Tests;

/// <summary>
/// The two error shapes the APIs use and the two exception types that carry them: the raw API's
/// <c>{"error":"text"}</c>, the composed API's <c>{"error":{"code","message"}}</c>, and a success status
/// whose body does not match the contract.
/// </summary>
public sealed class ErrorHandlingTests
{
    [Fact]
    public async Task A_raw_400_carries_the_server_message_and_no_code()
    {
        var client = TestClient.WithBody(Fixtures.Load("error-raw.json"), HttpStatusCode.BadRequest);

        var exception = await Assert.ThrowsAsync<GeorsApiException>(
            () => client.Raw.SearchAsync(new GeorsSearchRequest { Q = "x", Limit = 99 }));

        Assert.Equal(HttpStatusCode.BadRequest, exception.StatusCode);
        Assert.Equal("'limit' must be at most 50", exception.Message);
        Assert.Null(exception.ErrorCode);
        Assert.True(exception.IsRequestError);
        Assert.False(exception.IsServerError);
        Assert.Equal("http://10.0.0.242:2322/search?q=x&limit=99", exception.RequestUri!.ToString());
        Assert.Contains("at most 50", exception.ResponseBody);
    }

    [Fact]
    public async Task A_raw_500_is_a_server_error_whose_text_is_prefixed()
    {
        var client = TestClient.WithBody(
            "{\"error\":\"internal error: index failure\"}",
            HttpStatusCode.InternalServerError);

        var exception = await Assert.ThrowsAsync<GeorsApiException>(
            () => client.Raw.GetStatusAsync());

        Assert.Equal(HttpStatusCode.InternalServerError, exception.StatusCode);
        Assert.Equal("internal error: index failure", exception.Message);
        Assert.True(exception.IsServerError);
        Assert.False(exception.IsRequestError);
    }

    [Fact]
    public async Task A_composed_404_carries_the_code_and_the_message()
    {
        var client = TestClient.WithBody(Fixtures.Load("error-composed.json"), HttpStatusCode.NotFound);

        var exception = await Assert.ThrowsAsync<GeorsApiException>(
            () => client.Composed.PlaceAsync("N", 1));

        Assert.Equal(HttpStatusCode.NotFound, exception.StatusCode);
        Assert.Equal("not_found", exception.ErrorCode);
        Assert.Equal("unknown place N1", exception.Message);
        Assert.True(exception.IsRequestError);
    }

    [Fact]
    public async Task A_composed_502_is_an_upstream_error()
    {
        var client = TestClient.WithBody(
            "{\"error\":{\"code\":\"upstream_error\",\"message\":\"geors answered 500\"}}",
            HttpStatusCode.BadGateway);

        var exception = await Assert.ThrowsAsync<GeorsApiException>(
            () => client.Composed.GetCategoriesAsync());

        Assert.Equal(HttpStatusCode.BadGateway, exception.StatusCode);
        Assert.Equal("upstream_error", exception.ErrorCode);
        Assert.True(exception.IsServerError);
    }

    [Fact]
    public async Task A_composed_503_busy_is_flagged_as_worth_retrying()
    {
        var client = TestClient.WithBody(
            "{\"error\":{\"code\":\"busy\",\"message\":\"too many upstream calls in flight\"}}",
            HttpStatusCode.ServiceUnavailable);

        var exception = await Assert.ThrowsAsync<GeorsApiException>(
            () => client.Composed.BatchAsync(new ComposedBatchRequest()));

        Assert.Equal(HttpStatusCode.ServiceUnavailable, exception.StatusCode);
        Assert.True(exception.IsBusy);
        Assert.Equal("busy", exception.ErrorCode);
    }

    [Fact]
    public async Task A_non_json_error_body_falls_back_to_the_status()
    {
        var client = TestClient.WithBody("<html>502 Bad Gateway</html>", HttpStatusCode.BadGateway);

        var exception = await Assert.ThrowsAsync<GeorsApiException>(
            () => client.Composed.GetCategoriesAsync());

        Assert.Equal(HttpStatusCode.BadGateway, exception.StatusCode);
        Assert.Null(exception.ErrorCode);
        Assert.Contains("502", exception.Message);
        Assert.Equal("<html>502 Bad Gateway</html>", exception.ResponseBody);
    }

    [Fact]
    public async Task An_unreadable_success_body_is_a_protocol_error_not_an_api_error()
    {
        var client = TestClient.WithBody("this is not json");

        var exception = await Assert.ThrowsAsync<GeorsProtocolException>(
            () => client.Raw.SearchAsync(new GeorsSearchRequest { Q = "x" }));

        Assert.Equal("http://10.0.0.242:2322/search?q=x", exception.RequestUri!.ToString());
        Assert.Equal("this is not json", exception.ResponseBody);
        Assert.Contains("FeatureCollection", exception.Message);
    }

    [Fact]
    public async Task An_empty_success_body_is_a_protocol_error()
    {
        var client = TestClient.WithBody(string.Empty);

        var exception = await Assert.ThrowsAsync<GeorsProtocolException>(
            () => client.Composed.GetCategoriesAsync());

        Assert.Contains("empty body", exception.Message);
    }

    [Fact]
    public async Task A_wrong_shaped_body_surfaces_the_json_failure()
    {
        // A feature collection whose features member is an object instead of an array.
        var client = TestClient.WithBody("{\"type\":\"FeatureCollection\",\"features\":{}}");

        await Assert.ThrowsAsync<GeorsProtocolException>(
            () => client.Raw.SearchAsync(new GeorsSearchRequest { Q = "x" }));
    }
}
