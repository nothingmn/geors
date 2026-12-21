using System.Text.Json.Serialization;
using Geors.Client.GeoJson;

namespace Geors.Client.Raw;

/// <summary>
/// Parameters of <c>GET /search</c> (alias <c>GET /api</c>). At least one of <see cref="Q"/>,
/// <see cref="Lat"/>+<see cref="Lon"/> or <see cref="Bbox"/> must be set; the server answers 400
/// otherwise. Nothing is validated client-side.
/// </summary>
/// <remarks>
/// When <see cref="Q"/> is set the point only biases ranking and centres <see cref="Radius"/>. When
/// <see cref="Q"/> is absent and the point is set the result is nearest-first, like <c>/nearest</c>.
/// When only <see cref="Bbox"/> is set the result is most-important-first.
/// </remarks>
public sealed class GeorsSearchRequest
{
    /// <summary>
    /// Free text. The last word is treated as a prefix unless <see cref="Autocomplete"/> is false or the
    /// text ends in a space. Commas are tokenised away, so they are not address structure.
    /// </summary>
    public string? Q { get; set; }

    /// <summary>Focus latitude in <c>[-90, 90]</c>; must be given with <see cref="Lon"/>.</summary>
    public double? Lat { get; set; }

    /// <summary>Focus longitude in <c>[-180, 180]</c>; must be given with <see cref="Lat"/>.</summary>
    public double? Lon { get; set; }

    /// <summary>Hard distance filter in metres, <c>&gt; 0</c> and <c>&lt;= 500000</c>; requires a point.</summary>
    public double? Radius { get; set; }

    /// <summary>Hard bounding-box filter. Intersects with <see cref="Radius"/> rather than unioning.</summary>
    public GeorsBoundingBox? Bbox { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country codes, any case. A country with no loaded partition is a 400.</summary>
    public IReadOnlyList<string>? Country { get; set; }

    /// <summary>Layers to search. Null means all nine.</summary>
    public IReadOnlyList<GeorsLayer>? Layers { get; set; }

    /// <summary>
    /// Classifying-tag filter, sent as a repeated parameter. One value each:
    /// <c>amenity</c>, <c>amenity:cafe</c>, <c>:cafe</c>, or <c>!amenity:parking</c> to exclude.
    /// Commas inside a single value are also accepted by the server as a separator.
    /// </summary>
    public IReadOnlyList<string>? OsmTag { get; set; }

    /// <summary>Maximum results, <c>1..=50</c> (server default 10).</summary>
    public int? Limit { get; set; }

    /// <summary>Name language, e.g. <c>en</c>; an unmatched language silently falls back.</summary>
    public string? Lang { get; set; }

    /// <summary>Treat the last word as a prefix (server default true).</summary>
    public bool? Autocomplete { get; set; }

    /// <summary>Point or full geometry (server default <see cref="GeorsGeometryMode.Point"/>).</summary>
    public GeorsGeometryMode? Geometry { get; set; }
}

/// <summary>
/// Parameters of <c>GET /reverse</c>: what is at a point. Both coordinates are required. Results come
/// back ascending by distance, and the default layer set is <c>house,poi,street,locality</c> — narrower
/// than <c>/nearest</c>.
/// </summary>
public sealed class GeorsReverseRequest
{
    /// <summary>Latitude in <c>[-90, 90]</c>. Required.</summary>
    public double? Lat { get; set; }

    /// <summary>Longitude in <c>[-180, 180]</c>. Required.</summary>
    public double? Lon { get; set; }

    /// <summary>Search radius in metres, <c>&gt; 0</c> and <c>&lt;= 500000</c> (server default 1000).</summary>
    public double? Radius { get; set; }

    /// <summary>Maximum results, <c>1..=50</c> (server default 1).</summary>
    public int? Limit { get; set; }

    /// <summary>Layers to search. Null means the server's address-like default set, not all layers.</summary>
    public IReadOnlyList<GeorsLayer>? Layers { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country codes.</summary>
    public IReadOnlyList<string>? Country { get; set; }

    /// <summary>Classifying-tag filter, sent as a repeated parameter.</summary>
    public IReadOnlyList<string>? OsmTag { get; set; }

    /// <summary>Name language.</summary>
    public string? Lang { get; set; }

    /// <summary>Point or full geometry.</summary>
    public GeorsGeometryMode? Geometry { get; set; }
}

/// <summary>
/// Parameters of <c>GET /nearest</c>: exactly the k nearest places, no text query. Results are ordered by
/// distance and <c>distance</c> is always present. There is no <c>q</c> on this route.
/// </summary>
public sealed class GeorsNearestRequest
{
    /// <summary>Latitude in <c>[-90, 90]</c>. Required.</summary>
    public double? Lat { get; set; }

    /// <summary>Longitude in <c>[-180, 180]</c>. Required.</summary>
    public double? Lon { get; set; }

    /// <summary>Maximum results, <c>1..=50</c> (server default 5).</summary>
    public int? Limit { get; set; }

    /// <summary>Optional upper distance cap in metres, <c>&gt; 0</c> and <c>&lt;= 500000</c>. No cap by default.</summary>
    public double? Radius { get; set; }

    /// <summary>Layers to search. Null means all nine, unlike <c>/reverse</c>.</summary>
    public IReadOnlyList<GeorsLayer>? Layers { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country codes.</summary>
    public IReadOnlyList<string>? Country { get; set; }

    /// <summary>
    /// Classifying-tag filter, applied during the k-NN walk, so the k returned really are the k nearest
    /// of that category.
    /// </summary>
    public IReadOnlyList<string>? OsmTag { get; set; }

    /// <summary>Name language.</summary>
    public string? Lang { get; set; }

    /// <summary>Point or full geometry.</summary>
    public GeorsGeometryMode? Geometry { get; set; }
}

/// <summary>
/// Parameters of <c>GET /lookup</c>: places by OSM id or Nominatim <c>place_id</c>. Results come back in
/// request order and unknown ids are silently skipped, so match features by
/// <see cref="GeorsPlaceProperties.OsmType"/> and <see cref="GeorsPlaceProperties.OsmId"/>, never by
/// position.
/// </summary>
public sealed class GeorsLookupRequest
{
    /// <summary>
    /// Up to 50 ids: <c>N123</c>, <c>W123</c>, <c>R123</c> or <c>P123</c> for a Nominatim
    /// <c>place_id</c>. Required; sent comma-separated.
    /// </summary>
    public IReadOnlyList<string>? OsmIds { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country codes, narrowing which partitions are searched.</summary>
    public IReadOnlyList<string>? Country { get; set; }

    /// <summary>Name language.</summary>
    public string? Lang { get; set; }

    /// <summary>Point or full geometry.</summary>
    public GeorsGeometryMode? Geometry { get; set; }
}

/// <summary>
/// Parameters of <c>GET /contains</c>: administrative areas containing a point, most specific first.
/// Only area layers are accepted — <c>house</c>, <c>poi</c> and <c>street</c> are a 400.
/// </summary>
public sealed class GeorsContainsRequest
{
    /// <summary>Latitude in <c>[-90, 90]</c>. Required.</summary>
    public double? Lat { get; set; }

    /// <summary>Longitude in <c>[-180, 180]</c>. Required.</summary>
    public double? Lon { get; set; }

    /// <summary>Area layers only: <c>locality</c> through <c>country</c>.</summary>
    public IReadOnlyList<GeorsLayer>? Layers { get; set; }

    /// <summary>ISO 3166-1 alpha-2 country codes.</summary>
    public IReadOnlyList<string>? Country { get; set; }

    /// <summary>Name language.</summary>
    public string? Lang { get; set; }

    /// <summary>Point or full geometry. <c>full</c> is the usual choice: it returns the boundary.</summary>
    public GeorsGeometryMode? Geometry { get; set; }
}

/// <summary>
/// The body of <c>GET /status</c>: what the server has loaded, not what is on disk. A partition rewritten
/// a second ago still shows its old numbers until the watcher reloads.
/// </summary>
public sealed class GeorsStatusResponse
{
    /// <summary>Always <c>ok</c>. A constant, not a data check.</summary>
    [JsonPropertyName("status")]
    public string? Status { get; set; }

    /// <summary>The build version compiled into the binary, e.g. <c>0.1.0</c>.</summary>
    [JsonPropertyName("version")]
    public string? Version { get; set; }

    /// <summary>
    /// The contents of the data directory's <c>GENERATION</c> file at load time, in
    /// <c>&lt;unix_seconds&gt;.&lt;nanoseconds&gt;</c> form. This is the reload marker: compare it to
    /// detect a reload. Absent when the file did not exist.
    /// </summary>
    [JsonPropertyName("generation")]
    public string? Generation { get; set; }

    /// <summary>Unix seconds when this process opened the current data. Changes on every reload.</summary>
    [JsonPropertyName("loaded_unix")]
    public long? LoadedUnix { get; set; }

    /// <summary>One entry per loaded partition, sorted by directory name.</summary>
    [JsonPropertyName("partitions")]
    [JsonConverter(typeof(GeorsListConverter<GeorsPartitionStatus>))]
    public List<GeorsPartitionStatus> Partitions { get; set; } = new();

    /// <summary>
    /// The tracked sources from <c>sources.json</c>. Omitted entirely when that file is missing or
    /// unreadable — treat null as "no source registry", not as an empty one.
    /// </summary>
    [JsonPropertyName("sources")]
    public List<GeorsSourceStatus>? Sources { get; set; }
}

/// <summary>One loaded partition, as <c>/status</c> reports it.</summary>
public sealed class GeorsPartitionStatus
{
    /// <summary>Directory name: a country code, or <c>&lt;cc&gt;@&lt;source&gt;</c> for a further part of a country.</summary>
    [JsonPropertyName("partition")]
    public string? Partition { get; set; }

    /// <summary>Lowercase ISO 3166-1 alpha-2 code of the partition.</summary>
    [JsonPropertyName("country_code")]
    public string? CountryCode { get; set; }

    /// <summary>Readable country name, when the import recorded one.</summary>
    [JsonPropertyName("country_name")]
    public string? CountryName { get; set; }

    /// <summary>Number of places in the partition.</summary>
    [JsonPropertyName("places")]
    public long? Places { get; set; }

    /// <summary>Places per layer, keyed by layer name. Layers with no places may be absent.</summary>
    [JsonPropertyName("layers")]
    public Dictionary<string, long>? Layers { get; set; }

    /// <summary>The partition's bounding box in GeoJSON order.</summary>
    [JsonPropertyName("bbox")]
    public GeorsBoundingBox? Bbox { get; set; }

    /// <summary>The file the partition was imported from.</summary>
    [JsonPropertyName("source")]
    public string? Source { get; set; }

    /// <summary>Unix seconds of the import that wrote this partition.</summary>
    [JsonPropertyName("created_unix")]
    public long? CreatedUnix { get; set; }
}

/// <summary>One tracked update source, as <c>/status</c> reports it.</summary>
public sealed class GeorsSourceStatus
{
    /// <summary>Source name, as used by <c>geors update --sources</c>.</summary>
    [JsonPropertyName("name")]
    public string? Name { get; set; }

    /// <summary>URL or absolute path of the extract.</summary>
    [JsonPropertyName("location")]
    public string? Location { get; set; }

    /// <summary><c>pbf</c> or <c>dump</c>.</summary>
    [JsonPropertyName("format")]
    public string? Format { get; set; }

    /// <summary>Whether replication diffs are applied to a kept base PBF.</summary>
    [JsonPropertyName("diffs")]
    public bool? Diffs { get; set; }

    /// <summary>Countries imported from this source, when that flag was set.</summary>
    [JsonPropertyName("countries")]
    public List<string>? Countries { get; set; }

    /// <summary>Whether the import took all countries in the extract.</summary>
    [JsonPropertyName("all_countries")]
    public bool? AllCountries { get; set; }

    /// <summary>Default country for this source, when one was set.</summary>
    [JsonPropertyName("default_country")]
    public string? DefaultCountry { get; set; }

    /// <summary>Path of the Wikipedia importance file used for this source, when one was used.</summary>
    [JsonPropertyName("importance")]
    public string? Importance { get; set; }

    /// <summary>Import state and the last update error.</summary>
    [JsonPropertyName("state")]
    public GeorsSourceState? State { get; set; }
}

/// <summary>The import state of one tracked source.</summary>
public sealed class GeorsSourceState
{
    /// <summary>Version last imported — only the fields the source publishes.</summary>
    [JsonPropertyName("version")]
    public GeorsSourceVersion? Version { get; set; }

    /// <summary>Partition directories this source wrote.</summary>
    [JsonPropertyName("partitions")]
    public List<string>? Partitions { get; set; }

    /// <summary>Unix seconds of the last import.</summary>
    [JsonPropertyName("imported_at")]
    public long? ImportedAt { get; set; }

    /// <summary>Unix seconds of the last upstream check.</summary>
    [JsonPropertyName("checked_at")]
    public long? CheckedAt { get; set; }

    /// <summary>The last update error, cleared on the next success. The field to watch.</summary>
    [JsonPropertyName("last_error")]
    public string? LastError { get; set; }

    /// <summary>Local PBF that diffs are applied to.</summary>
    [JsonPropertyName("base")]
    public string? Base { get; set; }

    /// <summary>Replication state of the base file.</summary>
    [JsonPropertyName("replication")]
    public GeorsReplicationState? Replication { get; set; }
}

/// <summary>The upstream version a source was last imported at.</summary>
public sealed class GeorsSourceVersion
{
    /// <summary>Replication sequence number.</summary>
    [JsonPropertyName("sequence")]
    public long? Sequence { get; set; }

    /// <summary>Upstream timestamp, as the source publishes it (an ISO 8601 string).</summary>
    [JsonPropertyName("timestamp")]
    public string? Timestamp { get; set; }

    /// <summary>MD5 of the downloaded file.</summary>
    [JsonPropertyName("md5")]
    public string? Md5 { get; set; }

    /// <summary>HTTP ETag of the downloaded file.</summary>
    [JsonPropertyName("etag")]
    public string? Etag { get; set; }

    /// <summary>HTTP Last-Modified of the downloaded file.</summary>
    [JsonPropertyName("last_modified")]
    public string? LastModified { get; set; }

    /// <summary>Size in bytes.</summary>
    [JsonPropertyName("size")]
    public long? Size { get; set; }

    /// <summary>
    /// Local file's modification time in Unix seconds. A number on the wire (the engine stores it as a
    /// <c>u64</c>), not an ISO date; only local sources publish it.
    /// </summary>
    [JsonPropertyName("mtime")]
    public long? Mtime { get; set; }
}

/// <summary>Replication state of a source's base file.</summary>
public sealed class GeorsReplicationState
{
    /// <summary>Base URL of the replication feed.</summary>
    [JsonPropertyName("base_url")]
    public string? BaseUrl { get; set; }

    /// <summary>Sequence number of the applied base.</summary>
    [JsonPropertyName("sequence")]
    public long? Sequence { get; set; }

    /// <summary>Unix seconds of the applied base's timestamp.</summary>
    [JsonPropertyName("timestamp")]
    public long? Timestamp { get; set; }
}
