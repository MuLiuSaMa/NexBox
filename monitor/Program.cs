using System.Text.Json;
using LibreHardwareMonitor.Hardware;
using System.Runtime.ExceptionServices;

namespace NexBoxMonitor;

class Program
{
    private static Computer? _computer;
    private static readonly SensorVisitor _visitor = new(_ => { });

    static int Main(string[] args)
    {
        // 捕获非托管崩溃（AccessViolationException 等 SEH 异常）
        AppDomain.CurrentDomain.FirstChanceException += (_, e) =>
        {
            if (e.Exception is AccessViolationException || e.Exception is NullReferenceException)
            {
                Console.Error.WriteLine($"[NexBoxMonitor] 首次触发异常: {e.Exception.GetType().Name}: {e.Exception.Message}");
            }
        };

        try
        {
            _computer = new Computer
            {
                IsCpuEnabled = true,
                IsGpuEnabled = true,
                IsMemoryEnabled = true,
                IsMotherboardEnabled = true,
                IsStorageEnabled = true,
                IsNetworkEnabled = false,
                IsControllerEnabled = false,
                IsPsuEnabled = false,
            };

            // 将 Computer.Open() 放在单独线程中，设置 15 秒超时
            // 【注意】这是安全网，不是核心修复
            // 核心修复是确保 PawnIO 在 Open() 之前已安装
            var openTask = Task.Run(() =>
            {
                try
                {
                    _computer.Open();
                    SafeAccept(_computer);
                    Console.Error.WriteLine("[NexBoxMonitor] Computer.Open() 完成");
                    // ASCII 就绪标记：Rust 端据此判断可以安全发送首次 read，避免固定等待
                    Console.Error.WriteLine("[NexBoxMonitor] READY");
                }
                catch (Exception ex)
                {
                    Console.Error.WriteLine($"[NexBoxMonitor] 硬件初始化异常: {ex.GetType().Name}: {ex.Message}");
                }
            });

            if (!openTask.Wait(TimeSpan.FromSeconds(15)))
            {
                Console.Error.WriteLine("[NexBoxMonitor] Computer.Open() 超时(15s)，PawnIO 可能在当前硬件上不兼容");
                // 进程仍然存活，已初始化的硬件可正常读取
            }

            var input = Console.In;
            Stream output = Console.OpenStandardOutput();
            using var jsonWriter = new SensorJsonWriter();
            var fallbackContext = new List<SensorReading>(16);

            while (true)
            {
                var line = input.ReadLine();
                if (line == null)
                    break; // parent closed stdin

                line = line.Trim();
                if (line.Length == 0)
                    continue;

                try
                {
                    var cmd = JsonSerializer.Deserialize<ReadCommand>(line);
                    if (cmd?.Cmd == "read")
                    {
                        SafeUpdateAndCollect(output, jsonWriter, fallbackContext);
                    }
                    else if (cmd?.Cmd == "exit")
                    {
                        break;
                    }
                }
                catch (JsonException)
                {
                    // ignore malformed input
                }
            }
        }
        catch (Exception ex)
        {
            var error = JsonSerializer.Serialize(new { error = $"{ex.GetType().Name}: {ex.Message}" });
            try { WriteJsonLine(Console.OpenStandardOutput(), error); } catch { }
            return 1;
        }
        finally
        {
            try { _computer?.Close(); } catch { }
        }

        return 0;
    }

    /// <summary>
    /// 安全执行 Accept：某些硬件在 Accept 时可能触发 AccessViolation
    /// </summary>
    static void SafeAccept(Computer computer)
    {
        try
        {
            computer.Accept(_visitor);
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[NexBoxMonitor] Accept 异常: {ex.GetType().Name}: {ex.Message}");
        }
    }

    /// <summary>
    /// 安全执行 Update + Collect，任何硬件崩溃都不会拖垮进程
    /// </summary>
    static void SafeUpdateAndCollect(
        Stream output,
        SensorJsonWriter jsonWriter,
        List<SensorReading> fallbackContext)
    {
        UpdateHardware(_computer!.Hardware);

        fallbackContext.Clear();
        jsonWriter.BeginSensors();
        SafeWriteLhmSensors(_computer.Hardware, jsonWriter, fallbackContext);

        int fallbackStart = fallbackContext.Count;
        SafeAppendTemperatureFallbacks(fallbackContext);
        for (int i = fallbackStart; i < fallbackContext.Count; i++)
            jsonWriter.WriteSensor(fallbackContext[i]);

        DateTime updatedAt = DateTime.UtcNow;
        jsonWriter.EndSensors();
        jsonWriter.BuildResponse(updatedAt);
        jsonWriter.WriteLine(output);
    }

    static void WriteJsonLine(Stream output, string json)
    {
        byte[] bytes = System.Text.Encoding.UTF8.GetBytes(json);
        output.Write(bytes, 0, bytes.Length);
        output.WriteByte(13);
        output.WriteByte(10);
        output.Flush();
    }

    static void WriteLhmSensors(
        IEnumerable<IHardware> hardwareList,
        SensorJsonWriter jsonWriter,
        List<SensorReading> fallbackContext)
    {
        foreach (var hw in hardwareList)
        {
            var subHardware = hw.SubHardware;
            if (subHardware.Length > 0)
                WriteLhmSensors(subHardware, jsonWriter, fallbackContext);

            string? hardwareName = null;
            string? hardwareType = null;
            string? subHardwareName = null;

            foreach (var sensor in hw.Sensors)
            {
                var sensorValue = sensor.Value;
                if (!sensorValue.HasValue)
                    continue;

                var value = sensorValue.Value;
                if (float.IsNaN(value) || float.IsInfinity(value))
                    continue;

                var sensorType = sensor.SensorType;
                if (sensorType == SensorType.Temperature
                    && !TemperatureFallback.IsPlausibleTemperature(value))
                    continue;

                if (hardwareName == null)
                {
                    hardwareName = hw.Name;
                    hardwareType = hw.HardwareType.ToString();
                    subHardwareName = subHardware.Length > 0 ? hardwareName : null;
                }

                string sensorName = sensor.Name;
                (string sensorTypeName, string? unit) = GetSensorTypeInfo(sensorType);
                jsonWriter.WriteSensor(
                    hardwareName,
                    hardwareType!,
                    subHardwareName,
                    sensorName,
                    sensorTypeName,
                    value,
                    unit);
                RememberFallbackContext(
                    fallbackContext,
                    hardwareName,
                    hardwareType!,
                    subHardwareName,
                    sensorName,
                    sensorType,
                    sensorTypeName,
                    value,
                    unit);
            }
        }
    }

    static void SafeWriteLhmSensors(
        IEnumerable<IHardware> hardwareList,
        SensorJsonWriter jsonWriter,
        List<SensorReading> fallbackContext)
    {
        try
        {
            WriteLhmSensors(hardwareList, jsonWriter, fallbackContext);
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[NexBoxMonitor] CollectSensors 异常: {ex.GetType().Name}: {ex.Message}");
        }
    }

    static void RememberFallbackContext(
        List<SensorReading> fallbackContext,
        string hardware,
        string hardwareType,
        string? subHardware,
        string name,
        SensorType sensorType,
        string sensorTypeName,
        float value,
        string? unit)
    {
        bool needsContext = sensorType == SensorType.Temperature
            || (hardwareType.StartsWith("Gpu", StringComparison.OrdinalIgnoreCase)
                && !ContainsGpuGroup(fallbackContext, hardware, hardwareType));
        if (!needsContext)
            return;

        fallbackContext.Add(new SensorReading
        {
            Hardware = hardware,
            HardwareType = hardwareType,
            SubHardware = subHardware,
            Name = name,
            SensorType = sensorTypeName,
            Value = value,
            Unit = unit
        });
    }

    static bool ContainsGpuGroup(List<SensorReading> sensors, string hardware, string hardwareType)
    {
        foreach (SensorReading sensor in sensors)
        {
            if (sensor.HardwareType.StartsWith("Gpu", StringComparison.OrdinalIgnoreCase)
                && sensor.Hardware == hardware
                && sensor.HardwareType == hardwareType)
            {
                return true;
            }
        }

        return false;
    }

    static void SafeAppendTemperatureFallbacks(List<SensorReading> sensors)
    {
        try
        {
            TemperatureFallback.AppendSensors(sensors);
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[NexBoxMonitor] 温度兜底读取异常: {ex.GetType().Name}: {ex.Message}");
        }
    }

    static void UpdateHardware(IEnumerable<IHardware> hardwareList)
    {
        foreach (var hw in hardwareList)
        {
            try
            {
                hw.Update();
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine($"[NexBoxMonitor] 硬件 \"{hw.Name}\" ({hw.HardwareType}) 更新失败: {ex.GetType().Name}: {ex.Message}");
            }

            if (hw.SubHardware.Length > 0)
            {
                try
                {
                    UpdateHardware(hw.SubHardware);
                }
                catch (Exception ex)
                {
                    Console.Error.WriteLine($"[NexBoxMonitor] 子硬件 \"{hw.Name}\" 更新失败: {ex.GetType().Name}: {ex.Message}");
                }
            }
        }
    }

    static (string Name, string? Unit) GetSensorTypeInfo(SensorType type)
    {
        return type switch
        {
            SensorType.Voltage => ("Voltage", "V"),
            SensorType.Clock => ("Clock", "MHz"),
            SensorType.Temperature => ("Temperature", "°C"),
            SensorType.Load => ("Load", "%"),
            SensorType.Fan => ("Fan", "RPM"),
            SensorType.Flow => ("Flow", "L/h"),
            SensorType.Control => ("Control", "%"),
            SensorType.Level => ("Level", "%"),
            SensorType.Power => ("Power", "W"),
            SensorType.Data => ("Data", "GB"),
            SensorType.SmallData => ("SmallData", "MB"),
            SensorType.Factor => ("Factor", ""),
            SensorType.Frequency => ("Frequency", "Hz"),
            SensorType.Throughput => ("Throughput", "B/s"),
            SensorType.Current => ("Current", "A"),
            SensorType.Energy => ("Energy", "mWh"),
            SensorType.Noise => ("Noise", "dBA"),
            SensorType.Humidity => ("Humidity", "%"),
            SensorType.TimeSpan => ("TimeSpan", "s"),
            _ => (type.ToString(), null)
        };
    }
}
