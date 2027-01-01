namespace NexBoxMonitor;

public class SensorReading
{
    public string Hardware { get; set; } = string.Empty;

    public string HardwareType { get; set; } = string.Empty;

    public string? SubHardware { get; set; }

    public string Name { get; set; } = string.Empty;

    public string SensorType { get; set; } = string.Empty;

    public float Value { get; set; }

    public string? Unit { get; set; }
}
